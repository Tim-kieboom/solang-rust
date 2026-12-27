//! `T.(x)`: the lossless casts between numbers (GRAMMAR 5.15 and 5.21), and the two that give the pointer and
//! the bytes of a `&str` (2.10 and 5.31).

use ast::{ArrayKind, Mutable};
use thir::{ExpressionKind, Reflected, Type, TypeId};
use utils::span::Span;
use vocab::{InternalType, Literal, Numeric};

use super::{Asker, BodyChecker, Typed};
use crate::{
    TypeFaultKind,
    infer::{Variable, is_float, is_integer},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn cast(
        &mut self,
        written: &hir::Type,
        value: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let target = self.written_type(written);
        // `This.(variant)`: the variant that reflection gives
        if let Some(Reflected::Variant(of, position)) = self.reflected(value)
            && of == target
        {
            return self.reflected_variant(of, position, span);
        }
        if let Some(result) = self.text_cast_result(target) {
            return self.text_cast(value, result, span);
        }
        let typed = self.expression(value);
        let (operand, variable) = self.operand(typed);
        if target == TypeId::ERROR {
            return self.error_node(span);
        }
        match self.numeric(target) {
            Some(numeric) if self.takes_type_of(value, numeric) => {
                let expected = self.inference.known(target);
                self.coerce(variable, expected, Asker::Nothing, span);
            }
            Some(_) => {}
            // `std` makes its pointers out of an address
            None if self.is_pointer(target) && self.in_standard() => {}
            None => return self.not_yet("this cast", span),
        }
        self.casts.push((variable, target, span));
        let result = self.inference.known(target);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    /// `T.()`, which only `[dyn]T` has so far.
    pub(super) fn default_value(&mut self, written: &hir::Type, span: Span) -> Typed {
        let target = self.written_type(written);
        let element = match self.checker.thir.types().get(target) {
            Type::Named { def, arguments } if Some(*def) == self.checker.language.dyn_array => {
                arguments.first().copied()
            }
            _ => None,
        };
        match (element, self.checker.language.empty_dyn_array) {
            (Some(element), Some(empty)) => self.empty_dyn_array(empty, element, span),
            _ => self.not_yet("a default value", span),
        }
    }

    /// What a cast to `target` gives when it is one of a `&str`: `Ptr<u8>.(text)` a pointer, and `[..]u8.(text)`,
    /// also written `<&[..]u8>.(text)`, the slice of its bytes.
    fn text_cast_result(&mut self, target: TypeId) -> Option<TypeId> {
        if self.points_at_bytes(target) {
            return Some(target);
        }
        let types = self.checker.thir.types();
        let slice = match *types.get(target) {
            Type::Reference {
                mutable: Mutable::Immut,
                inner,
            } => inner,
            _ => target,
        };
        let Type::Array {
            kind: ArrayKind::Unsized,
            element,
        } = *types.get(slice)
        else {
            return None;
        };
        let byte = matches!(types.get(element), Type::Primitive(InternalType::U8));
        byte.then(|| {
            self.checker.thir.intern(Type::Reference {
                mutable: Mutable::Immut,
                inner: slice,
            })
        })
    }

    /// Whether the type is `Ptr<u8>`, the one pointer a text gives (GRAMMAR 5.31).
    fn points_at_bytes(&self, r#type: TypeId) -> bool {
        let types = self.checker.thir.types();
        let Type::Named { def, arguments } = types.get(r#type) else {
            return false;
        };
        Some(*def) == self.checker.language.ptr
            && matches!(&**arguments, [pointee]
                if matches!(types.get(*pointee), Type::Primitive(InternalType::U8)))
    }

    fn text_cast(&mut self, value: hir::ExpressionId, result: TypeId, span: Span) -> Typed {
        let (operand, variable) = self.expression(value);
        // the source is known here: a call is typed in source order
        let source = self.inference.decide(variable, &mut self.checker.thir);
        if source == TypeId::ERROR {
            return self.error_node(span);
        }
        let types = self.checker.thir.types();
        let text = matches!(
            types.get(source),
            Type::Reference { inner, .. }
                if matches!(types.get(*inner), Type::Named { def, .. } if Some(*def) == self.checker.language.str)
        );
        if !text {
            return self.not_yet("this cast", span);
        }
        let result = self.inference.known(result);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    /// Whether `value` is a number without a suffix, maybe negated, that can be written as a `target`.
    fn takes_type_of(&self, value: hir::ExpressionId, target: Numeric) -> bool {
        match &self.source.expression(value).kind {
            hir::ExpressionKind::Literal(Literal::Int(_) | Literal::Uint(_)) => match target {
                Numeric::C(_) => true,
                Numeric::Primitive(primitive) => is_integer(primitive),
            },
            hir::ExpressionKind::Literal(Literal::Float(_)) => {
                matches!(target, Numeric::Primitive(primitive) if is_float(primitive))
            }
            hir::ExpressionKind::Unary {
                operator: ast::UnaryOperatorKind::Negative,
                operand,
            } => self.takes_type_of(*operand, target),
            _ => false,
        }
    }

    /// Whether the body that is checked is one of `std`.
    fn in_standard(&self) -> bool {
        let standard = self.checker.program.crates.by_name(crate::STANDARD_CRATE);
        standard.is_some_and(|standard| standard.krate() == self.def.krate())
    }

    fn is_pointer(&self, r#type: TypeId) -> bool {
        let language = &self.checker.language;
        matches!(
            self.checker.thir.types().get(r#type),
            Type::Named { def, .. } if Some(*def) == language.ptr || Some(*def) == language.ptr_mut
        )
    }

    /// Whether the cast is between a pointer and the `uint` it is a `distinct` one of.
    fn is_address_cast(&self, from: TypeId, to: TypeId) -> bool {
        let address = |r#type: TypeId| {
            matches!(
                self.checker.thir.types().get(r#type),
                Type::Primitive(InternalType::Uint)
            )
        };
        self.is_pointer(from) && address(to) || address(from) && self.is_pointer(to)
    }

    fn numeric(&self, r#type: TypeId) -> Option<Numeric> {
        match self.checker.thir.types().get(r#type) {
            Type::Primitive(primitive) if is_integer(*primitive) || is_float(*primitive) => {
                Some(Numeric::Primitive(*primitive))
            }
            Type::Named { def, .. } => self
                .checker
                .language
                .c_types
                .get(def)
                .copied()
                .map(Numeric::C),
            _ => None,
        }
    }

    pub(super) fn check_cast(&mut self, from: Variable, to: TypeId, span: Span) {
        let from = self.inference.finish(from, &mut self.checker.thir);
        if from == TypeId::ERROR || from == to {
            return;
        }
        // and the address back out of one
        if self.in_standard() && self.is_address_cast(from, to) {
            return;
        }
        let (Some(source), Some(target)) = (self.numeric(from), self.numeric(to)) else {
            self.unsupported("this cast", span);
            return;
        };
        // `std.ffi` casts its types to and from the integers only (GRAMMAR 5.21)
        let c_to_c_or_float = match (source, target) {
            (Numeric::C(_), Numeric::C(_)) => true,
            (Numeric::C(_), Numeric::Primitive(other))
            | (Numeric::Primitive(other), Numeric::C(_)) => is_float(other),
            (Numeric::Primitive(_), Numeric::Primitive(_)) => false,
        };
        if c_to_c_or_float {
            self.unsupported("this cast", span);
        } else if !source.converts_losslessly(target) {
            let kind = TypeFaultKind::LossyCast {
                from: name(source),
                to: name(target),
            };
            self.fault(kind, span);
        }
    }
}

fn name(numeric: Numeric) -> Box<str> {
    match numeric {
        Numeric::Primitive(primitive) => primitive.as_str().into(),
        Numeric::C(c_type) => c_type.name().into(),
    }
}
