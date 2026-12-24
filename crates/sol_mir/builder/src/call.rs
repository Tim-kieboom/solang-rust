//! Calls of functions, associated functions and methods.

use collect::DefId;
use mir::{Operand, Place, TerminatorKind, Unwind};
use thir::{Argument, ExpressionId, Item, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::InternalType;

use crate::body::{Builder, Lowered, Stop};

impl Builder<'_> {
    pub(crate) fn call(
        &mut self,
        function: DefId,
        receiver: Option<ExpressionId>,
        arguments: &[Argument],
        destination: Place,
        r#type: TypeId,
        span: Span,
    ) -> Lowered<()> {
        // a function of this crate, or one of another that typeck recorded
        let Some(Item::Function(signature)) = self.thir.shape(function) else {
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
                None => self.default_value(function, position, &parameters)?,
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
}
