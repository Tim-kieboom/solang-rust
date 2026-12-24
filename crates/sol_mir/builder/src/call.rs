//! Calls of functions, associated functions and methods.

use mir::{FunctionRef, Operand, Place, TerminatorKind, Unwind};
use thir::{Argument, ExpressionId, Item, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::InternalType;

use crate::body::{Builder, Lowered, Stop};

impl Builder<'_> {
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

        let mut values: Vec<_> = receiver.into_iter().collect();
        values.extend(arguments.iter().map(|argument| argument.value));
        let mut operands = self.operands(&values)?.into_iter();
        let receiver: Option<Operand> = receiver.and_then(|_| operands.next());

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
                    let r#type = signature.parameters[position].r#type;
                    self.default_call(&function, position, r#type, &parameters, span)?
                }
            };
            parameters.push(value);
        }
        let passed: Vec<_> = receiver.into_iter().chain(parameters).collect();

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

    /// Calls the default value at `position` of `function`, which gets its type parameters from the call, in
    /// a generic body of this crate or in another crate.
    fn default_call(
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
                ..function.clone()
            },
            arguments: Arr::from_vec(parameters.to_vec()),
            destination: value.clone(),
            target: Some(next),
            unwind: Unwind::Continue,
        };
        self.terminate(call, span);
        self.block = next;
        Ok(Operand::Copy(value))
    }
}
