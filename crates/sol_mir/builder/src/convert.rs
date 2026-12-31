//! `T.tryFrom(x)` between numbers.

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
    /// `T` holds `x` exactly when going there and back gives `x` again, and
    /// - between integers, with the same sign,
    /// - between an integer and a float, the float is `below` what the integer cannot hold,
    /// - between floats, also when `x` is a NaN, which each of them has.
    pub(crate) fn try_cast(
        &mut self,
        place: Place,
        option: TypeId,
        value: ExpressionId,
        below: Option<f64>,
        span: Span,
    ) -> Lowered<()> {
        let Type::Named { arguments, .. } = self.thir.types().get(option) else {
            return Err(Stop::Unsupported);
        };
        let &[to] = &**arguments else {
            return Err(Stop::Unsupported);
        };
        let mut operand = self.operand(value)?;
        let mut from = self.checked(value)?.r#type;
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));

        let cast = |operand, r#type| Rvalue::Cast { operand, r#type };
        // asked of the types as written: what is made here is not in the table they are read from
        let floats = (self.is_float(from), self.is_float(to));
        // a `char` is tried as its number, and becomes one by way of it
        let u32 = self.mir.intern(Type::Primitive(InternalType::U32));
        if self.is_char(from) {
            operand = self.stored(cast(operand, u32), u32, span);
            from = u32;
        }
        let char = self.is_char(to).then_some(to);
        let to = if char.is_some() { u32 } else { to };
        let converted = self.stored(cast(operand.clone(), to), to, span);
        let back = self.stored(cast(converted.clone(), from), from, span);
        let binary = |operator, left, right| Rvalue::Binary {
            operator,
            left,
            right,
        };
        let same = binary(BinaryOperatorKind::Eq, back, operand.clone());
        let same = self.stored(same, bool, span);
        let fits = match floats {
            (false, false) => {
                let zero = self.literal(Literal::Int(0), from);
                let negative = binary(BinaryOperatorKind::Lesser, operand, zero);
                let negative = self.stored(negative, bool, span);
                let zero = self.literal(Literal::Int(0), to);
                let after = binary(BinaryOperatorKind::Lesser, converted.clone(), zero);
                let after = self.stored(after, bool, span);
                let signs = binary(BinaryOperatorKind::Eq, negative, after);
                let signs = self.stored(signs, bool, span);
                self.stored(binary(BinaryOperatorKind::And, same, signs), bool, span)
            }
            (true, true) => {
                let nan = binary(BinaryOperatorKind::NotEq, operand.clone(), operand);
                let nan = self.stored(nan, bool, span);
                self.stored(binary(BinaryOperatorKind::Or, same, nan), bool, span)
            }
            (from_float, _) => {
                let (float, r#type) = match from_float {
                    true => (operand, from),
                    false => (converted.clone(), to),
                };
                let Some(below) = below else {
                    return Err(Stop::Unsupported);
                };
                let below = self.literal(Literal::Float(below), r#type);
                let held = binary(BinaryOperatorKind::Lesser, float, below);
                let held = self.stored(held, bool, span);
                self.stored(binary(BinaryOperatorKind::And, same, held), bool, span)
            }
        };

        let fits = match char {
            Some(_) => self.and_a_char(fits, converted.clone(), bool, u32, span),
            None => fits,
        };
        self.option_of(place, fits, converted, char, span);
        Ok(())
    }

    /// `T.tryFrom(x)` of a limited type: `Some` of the value when it is from `low` to `high`.
    pub(crate) fn try_limit(
        &mut self,
        place: Place,
        option: TypeId,
        value: ExpressionId,
        (low, high): (i128, i128),
        span: Span,
    ) -> Lowered<()> {
        let Type::Named { arguments, .. } = self.thir.types().get(option) else {
            return Err(Stop::Unsupported);
        };
        let &[to] = &**arguments else {
            return Err(Stop::Unsupported);
        };
        let operand = self.operand(value)?;
        let base = self.checked(value)?.r#type;
        let bool = self.mir.intern(Type::Primitive(InternalType::Bool));
        let char = self.is_char(base);
        let bound = |number: i128| match char {
            true => u32::try_from(number)
                .ok()
                .and_then(char::from_u32)
                .map(Literal::Char),
            false => match i64::try_from(number) {
                Ok(number) => Some(Literal::Int(number)),
                Err(_) => u128::try_from(number).ok().map(Literal::Uint),
            },
        };
        let (Some(low), Some(high)) = (bound(low), bound(high)) else {
            return Err(Stop::Unsupported);
        };
        let binary = |operator, left, right| Rvalue::Binary {
            operator,
            left,
            right,
        };
        let low = self.literal(low, base);
        let above = binary(BinaryOperatorKind::GreaterEq, operand.clone(), low);
        let above = self.stored(above, bool, span);
        let high = self.literal(high, base);
        let below = binary(BinaryOperatorKind::LesserEQ, operand.clone(), high);
        let below = self.stored(below, bool, span);
        let fits = self.stored(binary(BinaryOperatorKind::And, above, below), bool, span);
        let converted = Rvalue::Cast {
            operand,
            r#type: to,
        };
        let converted = self.stored(converted, to, span);
        self.option_of(place, fits, converted, None, span);
        Ok(())
    }

    /// Writes `Some(converted)` to `place` when `fits`, else `None`. For a `char`, `converted` is its number.
    fn option_of(
        &mut self,
        place: Place,
        fits: Operand,
        converted: Operand,
        char: Option<TypeId>,
        span: Span,
    ) {
        let [some, none, join] = [(); 3].map(|()| self.body.alloc_block());
        self.branch_on(fits, some, none, span);
        for (block, variant, fields) in [(some, SOME, vec![converted]), (none, NONE, Vec::new())] {
            self.block = block;
            // only here the number is known to be a `char`
            let fields = match (char, fields.first()) {
                (Some(char), Some(code)) => {
                    let code = Rvalue::Cast {
                        operand: code.clone(),
                        r#type: char,
                    };
                    vec![self.stored(code, char, span)]
                }
                _ => fields,
            };
            let made = Rvalue::Variant {
                variant: variant.0,
                name: Ident::new(&mut SharedStrFactory::default(), variant.1, span),
                fields: Arr::from_vec(fields),
            };
            self.assign(place.clone(), made, span);
            self.terminate(TerminatorKind::Goto(join), span);
        }
        self.block = join;
    }

    /// Whether `fits` and `code`, a `u32`, is a `char`: no surrogate and not above the maximum.
    fn and_a_char(
        &mut self,
        fits: Operand,
        code: Operand,
        bool: TypeId,
        u32: TypeId,
        span: Span,
    ) -> Operand {
        use BinaryOperatorKind::{And, Greater, Lesser, Or};

        let test = |builder: &mut Self, operator, left: &Operand, right| {
            let value = Rvalue::Binary {
                operator,
                left: left.clone(),
                right,
            };
            builder.stored(value, bool, span)
        };
        let first = self.literal(Literal::Int(0xD800), u32);
        let below = test(self, Lesser, &code, first);
        let last = self.literal(Literal::Int(0xDFFF), u32);
        let above = test(self, Greater, &code, last);
        let maximum = self.literal(Literal::Int(0x11_0000), u32);
        let held = test(self, Lesser, &code, maximum);
        let beyond = test(self, And, &above, held);
        let is_char = test(self, Or, &below, beyond);
        test(self, And, &fits, is_char)
    }

    fn is_char(&self, r#type: TypeId) -> bool {
        matches!(
            self.thir.types().get(r#type),
            Type::Primitive(InternalType::Char)
        )
    }

    fn is_float(&self, r#type: TypeId) -> bool {
        matches!(
            self.thir.types().get(r#type),
            Type::Primitive(InternalType::F32 | InternalType::F64)
        )
    }

    /// `value` in a local of its own.
    fn stored(&mut self, value: Rvalue, r#type: TypeId, span: Span) -> Operand {
        let place = Place::local(self.temporary(r#type, span));
        self.assign(place.clone(), value, span);
        Operand::Copy(place)
    }
}
