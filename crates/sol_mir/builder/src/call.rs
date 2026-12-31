//! Calls of functions, associated functions and methods.

use ast::{BinaryOperatorKind, Mutable};
use collect::DefId;
use mir::Callee;
use mir::{FunctionRef, Operand, Place, Rvalue, TerminatorKind, Unwind};
use thir::CallKind;
use thir::{Argument, ExpressionId, Item, OperatorResolution, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::InternalType;

use crate::body::{Builder, Lowered, Stop};

/// How an operand reaches the method of its operator.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Passed {
    ByValue,
    /// the comparisons, which take neither side away
    ByReference,
}

impl Passed {
    pub(crate) fn of(operator: BinaryOperatorKind) -> Self {
        use BinaryOperatorKind::*;
        match operator {
            Eq | NotEq | Lesser | Greater | LesserEQ | GreaterEq => Self::ByReference,
            _ => Self::ByValue,
        }
    }
}

impl Builder<'_> {
    /// An operator of a trait: a call of `method` for the type of the first operand.
    pub(crate) fn operator_call(
        &mut self,
        destination: Place,
        method: DefId,
        operands: &[ExpressionId],
        passed: Passed,
        span: Span,
    ) -> Lowered<()> {
        let Some(first) = operands.first() else {
            return Err(Stop::Unsupported);
        };
        let this = self.checked(*first)?.r#type;
        let values = match passed {
            Passed::ByValue => self.operands(operands)?,
            // each is borrowed as soon as it is found: saving its value for later would move it
            Passed::ByReference => operands
                .iter()
                .map(|&operand| {
                    let value = self.operand(operand)?;
                    Ok(self.reference_of(value, this, Mutable::Immut, span))
                })
                .collect::<Lowered<_>>()?,
        };
        self.method_call(destination, method, this, values, span);
        Ok(())
    }

    /// `left op= right` through a trait: the method of `op=`, or `left = left op right`.
    pub(crate) fn operator_assign(
        &mut self,
        operator: BinaryOperatorKind,
        resolution: OperatorResolution,
        left: ExpressionId,
        right: ExpressionId,
        span: Span,
    ) -> Lowered<()> {
        let this = self.checked(left)?.r#type;
        let value = self.operand_before(right, &[left])?;
        let place = self.place_of(left)?;
        match resolution {
            OperatorResolution::TraitMethod(method) => {
                let reference = self.reference_of(Operand::Copy(place), this, Mutable::Mut, span);
                let none = self.mir.intern(Type::Primitive(InternalType::None));
                let result = Place::local(self.temporary(none, span));
                self.method_call(result, method, this, vec![reference, value], span);
            }
            OperatorResolution::AssignThrough(method) => {
                let result = Place::local(self.temporary(this, span));
                let operands = vec![self.read(place.clone(), this), value];
                self.method_call(result.clone(), method, this, operands, span);
                let result = self.read(result, this);
                self.assign(place, Rvalue::Use(result), span);
            }
            OperatorResolution::Builtin => {
                let current = Operand::Copy(place.clone());
                let value = self.checked_binary(operator, current, value, this, span)?;
                self.assign(place, value, span);
            }
        }
        Ok(())
    }

    /// A reference to `value`, which is of the type `r#type`. A value without a place gets one.
    fn reference_of(
        &mut self,
        value: Operand,
        r#type: TypeId,
        mutable: Mutable,
        span: Span,
    ) -> Operand {
        let place = match value {
            Operand::Copy(place) | Operand::Move(place) => place,
            value @ Operand::Constant(_) => {
                let place = Place::local(self.temporary(r#type, span));
                self.assign(place.clone(), Rvalue::Use(value), span);
                place
            }
        };
        let reference = self.mir.intern(Type::Reference {
            mutable,
            inner: r#type,
        });
        let result = Place::local(self.temporary(reference, span));
        self.assign(result.clone(), Rvalue::Reference { mutable, place }, span);
        Operand::Copy(result)
    }

    fn method_call(
        &mut self,
        destination: Place,
        method: DefId,
        this: TypeId,
        arguments: Vec<Operand>,
        span: Span,
    ) {
        let next = self.body.alloc_block();
        // `This`, and the parameters of a generic trait, which for an operator are `This` too
        let parameters = match self.thir.shape(method) {
            Some(Item::Function(signature)) => signature.generics.len().max(1),
            _ => 1,
        };
        let call = TerminatorKind::Call {
            function: FunctionRef {
                function: method,
                generics: vec![this; parameters].into(),
                default: None,
                callee: Default::default(),
            },
            arguments: Arr::from_vec(arguments),
            destination,
            target: Some(next),
            unwind: Unwind::Continue,
        };
        self.terminate(call, span);
        self.block = next;
    }

    pub(crate) fn call(
        &mut self,
        function: FunctionRef,
        receiver: Option<ExpressionId>,
        arguments: &[Argument],
        destination: Place,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<()> {
        // a function of this crate, or one of another that typeck recorded
        let Some(Item::Function(signature)) = self.thir.shape(function.function) else {
            return Err(Stop::Unsupported);
        };
        let never = matches!(
            self.thir.types().get(r#type),
            Type::Primitive(InternalType::Never)
        );

        let receiver_value = receiver;
        let mut values: Vec<_> = receiver.into_iter().collect();
        values.extend(arguments.iter().map(|argument| argument.value));
        let mut operands = self.operands(&values)?.into_iter();
        let receiver: Option<Operand> = receiver.and_then(|_| operands.next());
        let takes_mutably = signature.this.as_ref().is_some_and(|this| {
            matches!(
                self.thir.types().get(this.r#type),
                Type::Reference { mutable, .. } if mutable.is_mut()
            )
        });
        if let Some(Operand::Copy(place) | Operand::Move(place)) = &receiver
            && takes_mutably
            && place.projections.is_empty()
            && self.body.local(place.local).name.is_none()
        {
            self.body.mark_two_phase(place.local);
        }

        let mut given: Vec<Option<Operand>> = vec![None; signature.parameters.len()];
        for (argument, operand) in arguments.iter().zip(operands) {
            *given.get_mut(argument.index).ok_or(Stop::Unsupported)? = Some(operand);
        }
        let mut parameters: Vec<Operand> = Vec::with_capacity(given.len());
        for (position, operand) in given.into_iter().enumerate() {
            let value = match operand {
                Some(operand) => operand,
                // written out here when this crate has it and it names no type parameter
                None if function.generics.is_empty()
                    && function.function.krate() == self.thir.krate() =>
                {
                    self.default_value(function.function, position, &parameters)?
                }
                None => {
                    let mut r#type = signature.parameters[position].r#type;
                    // a literal default of a parameter whose type is one of the type parameters
                    if let Type::Parameter { index, .. } = self.thir.types().get(r#type)
                        && let Some(&argument) = function.generics.get(*index as usize)
                    {
                        r#type = argument;
                    }
                    self.default_call(&function, position, r#type, &parameters, span)?
                }
            };
            parameters.push(value);
        }
        let spans = self.argument_spans(receiver_value, arguments, parameters.len(), span);
        let passed: Vec<_> = receiver.into_iter().chain(parameters).collect();
        self.body.set_argument_spans(self.block, spans);

        // a function that never returns has no block to go on in
        let next = (!never).then(|| self.body.alloc_block());
        self.terminate(
            TerminatorKind::Call {
                function,
                arguments: Arr::from_vec(passed),
                destination,
                target: next,
                unwind: Unwind::Continue,
            },
            span,
        );
        self.block = next.ok_or(Stop::Diverged)?;
        Ok(())
    }

    /// `f(..)` of a closure, or of a type parameter with a `Fn(..)` bound: the closure lends itself to the
    /// function that is its body, which monomorphization finds by its type.
    pub(crate) fn call_value(
        &mut self,
        kind: CallKind,
        callee: ExpressionId,
        arguments: &[Argument],
        destination: Place,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<()> {
        let callee_type = self.source.expression(callee).r#type;
        let place = self.place_of(callee)?;
        let lent = match kind {
            CallKind::Fn => {
                self.reference_of(Operand::Copy(place), callee_type, Mutable::Immut, span)
            }
            CallKind::FnMut => {
                self.reference_of(Operand::Copy(place), callee_type, Mutable::Mut, span)
            }
            CallKind::FnOnce => self.read(place, callee_type),
        };

        let values: Vec<_> = arguments.iter().map(|argument| argument.value).collect();
        let mut given: Vec<Option<Operand>> = vec![None; arguments.len()];
        for (argument, operand) in arguments.iter().zip(self.operands(&values)?) {
            *given.get_mut(argument.index).ok_or(Stop::Unsupported)? = Some(operand);
        }
        let mut passed = vec![lent];
        for operand in given {
            passed.push(operand.ok_or(Stop::Unsupported)?);
        }
        let never = matches!(
            self.thir.types().get(r#type),
            Type::Primitive(InternalType::Never)
        );
        let function = FunctionRef {
            function: DefId::none(self.thir.krate()),
            generics: Box::new([callee_type]),
            default: None,
            callee: Callee::Value(kind),
        };
        let next = (!never).then(|| self.body.alloc_block());
        self.terminate(
            TerminatorKind::Call {
                function,
                arguments: Arr::from_vec(passed),
                destination,
                target: next,
                unwind: Unwind::Continue,
            },
            span,
        );
        self.block = next.ok_or(Stop::Diverged)?;
        Ok(())
    }

    /// A use of a constant of a package: its body is run, which takes nothing.
    pub(crate) fn read_constant(&mut self, constant: DefId, destination: Place, span: Span) {
        let function = FunctionRef {
            function: constant,
            generics: Default::default(),
            default: None,
            callee: Default::default(),
        };
        // a constant is a literal, so it has a value to go on with
        let next = self.body.alloc_block();
        self.terminate(
            TerminatorKind::Call {
                function,
                arguments: Arr::new(),
                destination,
                target: Some(next),
                unwind: Unwind::Continue,
            },
            span,
        );
        self.block = next;
    }

    /// Where each operand of a call is written: the receiver, then the parameters in their order. A default is
    /// written nowhere here, so it is marked as the call.
    fn argument_spans(
        &self,
        receiver: Option<ExpressionId>,
        arguments: &[Argument],
        parameters: usize,
        call: Span,
    ) -> Vec<Span> {
        let written = |value| self.source.expression(value).span;
        let given = (0..parameters).map(|position| {
            arguments
                .iter()
                .find(|argument| argument.index == position)
                .map_or(call, |argument| written(argument.value))
        });
        receiver.map(written).into_iter().chain(given).collect()
    }

    /// Calls the default value at `position` of `function`, which gets its type parameters from the call, in
    /// a generic body of this crate or in another crate.
    pub(crate) fn default_call(
        &mut self,
        function: &FunctionRef,
        position: usize,
        r#type: TypeId,
        parameters: &[Operand],
        span: Span,
    ) -> Lowered<Operand> {
        // the type would name the parameters of the callee, not those of this body
        if self.thir.types().has_parameter(r#type) {
            return Err(Stop::Unsupported);
        }
        let value = Place::local(self.temporary(r#type, span));
        let next = self.body.alloc_block();
        let call = TerminatorKind::Call {
            function: FunctionRef {
                default: Some(position),
                callee: Default::default(),
                ..function.clone()
            },
            arguments: Arr::from_vec(parameters.to_vec()),
            destination: value.clone(),
            target: Some(next),
            unwind: Unwind::Continue,
        };
        self.terminate(call, span);
        self.block = next;
        Ok(self.read(value, r#type))
    }
}
