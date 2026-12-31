//! Making a variant of an enum, `is` and `?`.

use ast::IsKind;
use mir::{
    Constant, ConstantKind, FunctionRef, Operand, Place, Projection, Rvalue, TerminatorKind, Unwind,
};
use thir::{
    Argument, Conversion, ConversionBy, ExpressionId, PatternId, TryExit, TryPayload, Type, TypeId,
};
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType, Literal};

use crate::body::{Builder, Lowered, Stop};
use crate::pattern::Binding;

impl Builder<'_> {
    /// The fields are evaluated in the order they are written, and stored in that of the declaration.
    pub(crate) fn variant(
        &mut self,
        variant: usize,
        name: &Ident,
        fields: &[Argument],
    ) -> Lowered<Rvalue> {
        let values: Vec<_> = fields.iter().map(|field| field.value).collect();
        let operands = self.operands(&values)?;
        let mut given: Vec<_> = fields
            .iter()
            .map(|field| field.index)
            .zip(operands)
            .collect();
        given.sort_by_key(|(index, _)| *index);
        Ok(Rvalue::Variant {
            variant,
            name: name.clone(),
            fields: Arr::from_vec(given.into_iter().map(|(_, operand)| operand).collect()),
        })
    }

    /// `value is pattern`, written to `place`. The names of the pattern are filled when it takes the value.
    pub(crate) fn is(
        &mut self,
        place: Place,
        value: ExpressionId,
        pattern: PatternId,
        kind: IsKind,
        span: Span,
    ) -> Lowered<()> {
        let tested = self.tested(value, &[])?;
        let mut fail = None;
        self.declare_alternatives(pattern)?;
        self.test(pattern, &tested, &mut fail)?;
        self.bind(pattern, &tested, Binding::All)?;
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));
        let answer = |holds: bool| {
            Rvalue::Use(Operand::Constant(Constant {
                kind: ConstantKind::Literal(Literal::Bool(holds)),
                r#type: bool,
            }))
        };
        let holds = kind == IsKind::Is;
        self.assign(place.clone(), answer(holds), span);
        if let Some(fail) = fail {
            let join = self.body.alloc_block();
            self.terminate(TerminatorKind::Goto(join), span);
            self.block = fail;
            self.assign(place, answer(!holds), span);
            self.terminate(TerminatorKind::Goto(join), span);
            self.block = join;
        }
        Ok(())
    }

    /// The one payload in `fields` as what `through` makes of it.
    fn converted(&mut self, through: &Conversion, fields: Vec<Operand>, span: Span) -> Operand {
        let result = Place::local(self.temporary(through.r#type, span));
        let fields = Arr::from_vec(fields);
        match &through.by {
            ConversionBy::Variant { at, name } => {
                let made = Rvalue::Variant {
                    variant: *at,
                    name: name.clone(),
                    fields,
                };
                self.assign(result.clone(), made, span);
            }
            ConversionBy::Cast(function) => {
                let next = self.body.alloc_block();
                let call = TerminatorKind::Call {
                    function: FunctionRef {
                        function: *function,
                        generics: Default::default(),
                        default: None,
                        callee: Default::default(),
                    },
                    arguments: fields,
                    destination: result.clone(),
                    target: Some(next),
                    unwind: Unwind::Continue,
                };
                self.terminate(call, span);
                self.block = next;
            }
        }
        Operand::Move(result)
    }

    /// `value?`: an exit variant returns the variant of the same name, and else the payload is written.
    pub(crate) fn r#try(
        &mut self,
        place: Place,
        r#type: TypeId,
        value: ExpressionId,
        success: &TryPayload,
        exits: &[TryExit],
        span: Span,
    ) -> Lowered<()> {
        // a `return` in a default would leave the function that omits it
        if !self.defaults.is_empty() {
            return Err(Stop::Unsupported);
        }
        let tested = self.tested(value, &[])?;
        let mut of = self.checked(value)?.r#type;
        while let Type::Reference { inner, .. } = *self.thir.types().get(of) {
            of = inner;
        }
        let owner = self.owner(of);
        // what is returned early leaves the value for good; behind a reference it can only be read
        let behind =
            tested.place.projections.iter().any(|projection| {
                matches!(projection, Projection::Dereference | Projection::Owned)
            });
        for exit in exits {
            let mut next = None;
            self.test_variant(exit.from, &tested, &mut next, span);
            let mut fields: Vec<_> = (0..exit.fields)
                .map(|index| {
                    let mut field = tested.place.clone();
                    field.projections.push(Projection::Variant {
                        variant: exit.from,
                        name: exit.name.clone(),
                        index,
                        owner,
                    });
                    match behind {
                        true => Operand::Copy(field),
                        false => Operand::Move(field),
                    }
                })
                .collect();
            if let Some(through) = &exit.through {
                let payload = self.converted(through, fields, span);
                fields = vec![payload];
            }
            let returned = Rvalue::Variant {
                variant: exit.to,
                name: exit.name.clone(),
                fields: Arr::from_vec(fields),
            };
            let result = Place::local(self.body.return_local());
            self.assign(result, returned, span);
            self.leave_scopes(0, span);
            self.terminate(TerminatorKind::Return, span);
            self.block = next.ok_or(Stop::Unsupported)?;
        }
        // a payload of type `none` has nothing to read
        if r#type == self.mir.intern(Type::Primitive(InternalType::None)) {
            self.assign_unit(place, span);
            return Ok(());
        }
        let mut payload = tested.place;
        payload.projections.push(Projection::Variant {
            variant: success.variant,
            name: success.name.clone(),
            index: 0,
            owner,
        });
        let value = self.read(payload, r#type);
        self.assign(place, Rvalue::Use(value), span);
        Ok(())
    }
}
