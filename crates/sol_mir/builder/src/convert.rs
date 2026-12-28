//! `T.tryFrom(x)` between integers.

use ast::BinaryOperatorKind;
use mir::{Operand, Place, Rvalue, TerminatorKind};
use thir::{ExpressionId, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType, Literal};

use crate::body::{Builder, Lowered, Stop};

/// The variants of `Option`, in the order `std` declares them.
const SOME: (usize, &str) = (0, "Some");
const NONE: (usize, &str) = (1, "None");

impl Builder<'_> {
    /// `x` fits `T` when going there and back gives `x` again, with the same sign.
    pub(crate) fn try_cast(
        &mut self,
        place: Place,
        option: TypeId,
        value: ExpressionId,
        span: Span,
    ) -> Lowered<()> {
        let Type::Named { arguments, .. } = self.thir.types().get(option) else {
            return Err(Stop::Unsupported);
        };
        let &[to] = &**arguments else {
            return Err(Stop::Unsupported);
        };
        let operand = self.operand(value)?;
        let from = self.checked(value)?.r#type;
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));

        let cast = |operand, r#type| Rvalue::Cast { operand, r#type };
        let converted = self.stored(cast(operand.clone(), to), to, span);
        let back = self.stored(cast(converted.clone(), from), from, span);
        let binary = |operator, left, right| Rvalue::Binary {
            operator,
            left,
            right,
        };
        let same = binary(BinaryOperatorKind::Eq, back, operand.clone());
        let same = self.stored(same, bool, span);
        let zero = self.literal(Literal::Int(0), from);
        let below = binary(BinaryOperatorKind::Lesser, operand, zero);
        let below = self.stored(below, bool, span);
        let zero = self.literal(Literal::Int(0), to);
        let after = binary(BinaryOperatorKind::Lesser, converted.clone(), zero);
        let after = self.stored(after, bool, span);
        let signs = self.stored(binary(BinaryOperatorKind::Eq, below, after), bool, span);
        let fits = self.stored(binary(BinaryOperatorKind::And, same, signs), bool, span);

        let [some, none, join] = [(); 3].map(|()| self.body.alloc_block());
        self.branch_on(fits, some, none, span);
        for (block, variant, fields) in [(some, SOME, vec![converted]), (none, NONE, Vec::new())] {
            self.block = block;
            let made = Rvalue::Variant {
                variant: variant.0,
                name: Ident::new(&mut SharedStrFactory::default(), variant.1, span),
                fields: Arr::from_vec(fields),
            };
            self.assign(place.clone(), made, span);
            self.terminate(TerminatorKind::Goto(join), span);
        }
        self.block = join;
        Ok(())
    }

    /// `value` in a local of its own.
    fn stored(&mut self, value: Rvalue, r#type: TypeId, span: Span) -> Operand {
        let place = Place::local(self.temporary(r#type, span));
        self.assign(place.clone(), value, span);
        Operand::Copy(place)
    }
}
