//! `T.(x)`: the lossless casts between numbers (GRAMMAR 5.15 and 5.21), and the two that give the pointer and
//! the bytes of a `&str` (2.10 and 5.31).

use ast::{ArrayKind, Mutable, Safety};
use collect::DefId;
use thir::{Argument, Arm, ExpressionKind, PatternKind, Reflected, Type, TypeId};
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType, Literal, Numeric};

use super::{Asker, BodyChecker, Typed};
use crate::{
    TypeFaultKind,
    infer::{Variable, is_float, is_integer},
};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Reports a call of the cast `function` where it is private.
    pub(super) fn may_call_cast(&mut self, function: DefId, target: TypeId, span: Span) {
        let visibility = self.checker.definition(function).map(|it| it.visibility());
        if let Some(visibility) = visibility
            && !self.checker.sees(self.def, function, visibility)
        {
            let name = self.type_name(target).into();
            self.fault(TypeFaultKind::PrivateItem { name }, span);
        }
    }

    pub(super) fn cast(
        &mut self,
        written: &hir::Type,
        value: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let target = self.cast_target(written, 1, span);
        // `This.(variant)`: the variant that reflection gives
        if let Some(Reflected::Variant(of, position)) = self.reflected(value)
            && of == target
        {
            return self.reflected_variant(of, position, span);
        }
        if let Some(result) = self.text_cast_result(target) {
            return self.text_cast(value, result, span);
        }
        if let Some(element) = self.fixed_element(target) {
            return self.fixed_array(target, element, value, span);
        }
        let casts = self.checker.casts(target, 1);
        if let Some(base) = self.checker.base_of(target, span) {
            return self.distinct_cast(target, base, &casts, value, span);
        }
        if !casts.is_empty() {
            let typed = self.expression(value);
            if let Some(made) = self.value_cast(target, typed, span) {
                return made;
            }
            return self.written_cast(target, &casts, (value, typed), span);
        }
        let typed = self.expression(value);
        if let Some(made) = self.value_cast(target, typed, span) {
            return made;
        }
        // before the value is read through its reference: `<&Base>.(&value)` keeps it
        if self.gives_base(typed.1, target, span) {
            let result = self.inference.known(target);
            return self.node(ExpressionKind::Cast(typed.0), span, result);
        }
        let (operand, variable) = self.operand(typed);
        if target == TypeId::ERROR {
            return self.error_node(span);
        }
        if self.is_limited(target) {
            return self.cast_into_limited(target, variable, span);
        }
        match self.numeric(target) {
            Some(numeric) if self.takes_type_of(value, numeric) => {
                let expected = self.inference.known(target);
                self.coerce(variable, expected, Asker::Nothing, span);
            }
            Some(_) => {}
            None if self.is_char(target) => {}
            // `std` makes its pointers out of an address, and a box out of one
            None if (self.is_pointer(target) || self.is_box(target)) && self.in_standard() => {}
            None => return self.not_yet("this cast", span),
        }
        self.casts.push((variable, target, span));
        let result = self.inference.known(target);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    /// `T.(e)`, where `T` is the `as` type of the enum of `e`: the value of its variant (GRAMMAR 2.7). A
    /// `match` over the variants gives it, so `e` is only read.
    fn value_cast(&mut self, target: TypeId, typed: Typed, span: Span) -> Option<Typed> {
        // asking does not decide the type of a number that is written
        let types = self.checker.thir.types();
        let of = self.inference.reference(typed.1, types);
        let (def, _) = self.inference.named(of.map_or(typed.1, |it| it.1), types)?;
        let of = self.checker.thir.intern(Type::named(def));
        let values = self
            .checker
            .values_of(of)
            .filter(|it| it.r#type == target)?;
        let enumeration = self.checker.enum_of(def)?;
        let (scrutinee, tested) = self.operand(typed);
        let result = self.inference.known(target);
        let arms: Vec<_> = enumeration
            .variants
            .iter()
            .zip(&*values.literals)
            .enumerate()
            .map(|(position, (variant, literal))| {
                let kind = PatternKind::Variant {
                    variant: position,
                    name: variant.name.clone(),
                    fields: Arr::new(),
                };
                Arm {
                    pattern: self.made_pattern(kind, tested, span),
                    guard: None,
                    body: self
                        .node(ExpressionKind::Literal(literal.clone()), span, result)
                        .0,
                }
            })
            .collect();
        let kind = ExpressionKind::Match {
            scrutinee,
            arms: Arr::from_vec(arms),
        };
        Some(self.node(kind, span, result))
    }

    /// `E.tryFrom(x)`: the variant whose value is `x`, as `?E`; only when no variant has a payload.
    pub(super) fn try_from_value(
        &mut self,
        def: DefId,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Option<Typed> {
        let enum_type = self.checker.thir.intern(Type::named(def));
        let values = self.checker.values_of(enum_type)?;
        let enumeration = self.checker.enum_of(def)?;
        let [argument] = arguments else {
            return None;
        };
        if enumeration
            .variants
            .iter()
            .any(|variant| !variant.fields.is_empty())
        {
            self.values(arguments);
            let name = self.checker.name_of(def);
            self.fault(TypeFaultKind::TryFromPayloadEnum { name }, span);
            return Some(self.error_node(span));
        }
        if !enumeration.generics.is_empty() {
            return None;
        }
        let option = self.checker.optional(enum_type, span);
        let Type::Named {
            def: option_def, ..
        } = *self.checker.thir.types().get(option)
        else {
            return Some(self.error_node(span));
        };
        let option_of = self.checker.enum_of(option_def)?;
        let position = |name: &str| {
            option_of
                .variants
                .iter()
                .position(|variant| variant.name.as_str() == name)
        };
        let (some, none) = (position("Some")?, position("None")?);

        let typed = self.expression(argument.value);
        let expected = self.inference.known(values.r#type);
        let written = self.source.expression(argument.value).span;
        let scrutinee = self.coerce_value(typed.0, typed.1, expected, Asker::Nothing, written);
        let result = self.inference.known(option);
        // a pattern tests the text behind the reference
        let tested = match *self.checker.thir.types().get(values.r#type) {
            Type::Reference { inner, .. } => self.inference.known(inner),
            _ => expected,
        };
        let mut arms = Vec::new();
        for (variant, literal) in values.literals.iter().enumerate() {
            let name = enumeration.variants[variant].name.clone();
            let kind = ExpressionKind::Variant {
                variant,
                name,
                fields: Arr::new(),
            };
            let value = self.typed(kind, span, enum_type).0;
            let kind = ExpressionKind::Variant {
                variant: some,
                name: option_of.variants[some].name.clone(),
                fields: Arr::from_vec(vec![Argument {
                    index: 0,
                    name: option_of.variants[some].fields[0].name.clone(),
                    value,
                }]),
            };
            arms.push(Arm {
                pattern: self.made_pattern(PatternKind::Literal(literal.clone()), tested, span),
                guard: None,
                body: self.node(kind, span, result).0,
            });
        }
        let kind = ExpressionKind::Variant {
            variant: none,
            name: option_of.variants[none].name.clone(),
            fields: Arr::new(),
        };
        arms.push(Arm {
            pattern: self.made_pattern(PatternKind::Wild, tested, span),
            guard: None,
            body: self.node(kind, span, result).0,
        });
        let kind = ExpressionKind::Match {
            scrutinee,
            arms: Arr::from_vec(arms),
        };
        Some(self.node(kind, span, result))
    }

    /// The element of a `[]T`.
    fn fixed_element(&self, target: TypeId) -> Option<TypeId> {
        match *self.checker.thir.types().get(target) {
            Type::Array {
                kind: ArrayKind::NoLen,
                element,
            } => Some(element),
            _ => None,
        }
    }

    /// `[]T.(list)`: a growable array gives its memory to a fixed one (GRAMMAR 5.15). The cast of `std`
    /// makes the struct that holds the parts of one.
    fn fixed_array(
        &mut self,
        target: TypeId,
        element: TypeId,
        value: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let typed = self.expression(value);
        self.fixed_from(target, element, (value, typed), span)
    }

    /// [`Self::fixed_array`] of a list that is typed already, which is written as `value`.
    pub(super) fn fixed_from(
        &mut self,
        target: TypeId,
        element: TypeId,
        (value, typed): (hir::ExpressionId, Typed),
        span: Span,
    ) -> Typed {
        let found = self.inference.decide(typed.1, &mut self.checker.thir);
        let dyn_array = self.checker.language.dyn_array;
        let listed = match self.checker.thir.types().get(found) {
            Type::Named { def, .. } => Some(*def) == dyn_array,
            _ => false,
        };
        let Some(def) = self.checker.language.fixed_array.filter(|_| listed) else {
            return self.not_yet("this cast", span);
        };
        let parts = self.checker.thir.intern(Type::Named {
            def,
            arguments: Arr::from_vec(vec![element]),
        });
        let [cast, ..] = *self.checker.casts(parts, 1) else {
            return self.not_yet("this cast", span);
        };
        let made = self.cast_call(cast, parts, Some((value, typed)), span);
        let (operand, _) = self.operand(made);
        let result = self.inference.known(target);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    /// `T.()`, a cast that the type declares.
    pub(super) fn default_value(&mut self, written: &hir::Type, span: Span) -> Typed {
        let target = self.cast_target(written, 0, span);
        match *self.checker.casts(target, 0) {
            [cast, ..] => self.cast_call(cast, target, None, span),
            _ => self.not_yet("a default value", span),
        }
    }

    /// The type a cast is written for. A generic type that is only named has casts that say its arguments.
    pub(super) fn cast_target(&mut self, written: &hir::Type, takes: usize, span: Span) -> TypeId {
        if let hir::TypeKind::Path(path) = &written.kind
            && let hir::Resolution::Definition(def) = path.resolution
            && path.tail.is_empty()
            && path.generics.is_empty()
        {
            let named = self.checker.named(def, span);
            if !self.checker.casts(named, takes).is_empty() {
                return named;
            }
        }
        self.written_type(written)
    }

    /// `D.(value)` of a `distinct` type: the built-in cast of its base, or one that is written.
    fn distinct_cast(
        &mut self,
        target: TypeId,
        base: TypeId,
        casts: &[DefId],
        value: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let typed = self.expression(value);
        // only its `tryFrom` makes a limited value
        if casts.is_empty() && self.is_limited(base) {
            return self.cast_into_limited(target, typed.1, span);
        }
        if !casts.is_empty() {
            let found = self.inference.decide(typed.1, &mut self.checker.thir);
            if found != base {
                return self.written_cast(target, casts, (value, typed), span);
            }
        }
        self.may_cast_into(target, span);
        let (operand, variable) = self.operand(typed);
        let expected = self.inference.known(base);
        self.coerce(variable, expected, Asker::Nothing, span);
        let result = self.inference.known(target);
        self.node(ExpressionKind::Cast(operand), span, result)
    }

    fn is_limited(&self, r#type: TypeId) -> bool {
        matches!(self.checker.thir.types().get(r#type), Type::Limited { .. })
    }

    /// There is no cast into a limited type: its `tryFrom` makes a value.
    fn cast_into_limited(&mut self, target: TypeId, from: Variable, span: Span) -> Typed {
        let kind = TypeFaultKind::MismatchedTypes {
            expected: self.type_name(target).into(),
            found: self.describe(from).into(),
        };
        self.fault(kind, span);
        self.error_node(span)
    }

    /// `T.tryFrom(x)` of a limited type, or of a `distinct` one over it; `None` when `def` is neither.
    pub(super) fn try_from_limited(
        &mut self,
        def: DefId,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Option<Typed> {
        let item = self.checker.item_of(def)?;
        if !matches!(item.kind, hir::ItemKind::Alias(_)) {
            return None;
        }
        let made = self.checker.named(def, span);
        let limited = self.checker.base_of(made, span).unwrap_or(made);
        let Type::Limited { base, low, high } = *self.checker.thir.types().get(limited) else {
            return None;
        };
        let [argument] = arguments else {
            return None;
        };
        let typed = self.expression(argument.value);
        let primitive = self.primitive(base);
        let expected = self.inference.known(primitive);
        let written = self.source.expression(argument.value).span;
        let operand = self.coerce_value(typed.0, typed.1, expected, Asker::Nothing, written);
        let option = self.checker.optional(made, span);
        let option = self.inference.known(option);
        let kind = ExpressionKind::TryLimit { operand, low, high };
        Some(self.node(kind, span, option))
    }

    /// The one of `casts` that takes what `value` is.
    fn written_cast(
        &mut self,
        target: TypeId,
        casts: &[DefId],
        value: (hir::ExpressionId, Typed),
        span: Span,
    ) -> Typed {
        if let [cast] = *casts {
            return self.cast_call(cast, target, Some(value), span);
        }
        let found = self.inference.decide(value.1.1, &mut self.checker.thir);
        let fitting = casts.iter().copied().find(|&cast| {
            self.checker.signature_of(cast).is_some_and(|signature| {
                matches!(&*signature.parameters, [one]
                    if self.checker.matches(one.r#type, found, &mut Vec::new()))
            })
        });
        match fitting {
            Some(cast) => self.cast_call(cast, target, Some(value), span),
            None => self.not_yet("this cast", span),
        }
    }

    /// Reports a cast from the base where the type does not let it be written.
    fn may_cast_into(&mut self, target: TypeId, span: Span) {
        let Type::Named { def, .. } = *self.checker.thir.types().get(target) else {
            return;
        };
        let Some(hir::ItemKind::Alias(alias)) = self.checker.item_of(def).map(|item| &item.kind)
        else {
            return;
        };
        let visibility = alias.base_visibility;
        if !self.checker.sees(self.def, def, visibility) {
            let name = self.type_name(target).into();
            self.fault(TypeFaultKind::PrivateItem { name }, span);
        }
    }

    /// Whether a cast of a value of `from` to `target` is the one a `distinct` type has to its base, by value or
    /// from a reference. Writing through a `&mut` can break what the type promises, so that one takes `unsafe`.
    fn gives_base(&mut self, from: Variable, target: TypeId, span: Span) -> bool {
        let Some(from) = self.inference.known_type(from) else {
            return false;
        };
        let reference = |types: &thir::TypeTable, r#type| match types.get(r#type) {
            Type::Reference { mutable, inner } => Some((*mutable, *inner)),
            _ => None,
        };
        let types = self.checker.thir.types();
        let may_write = self.safety == Safety::Unsafe;
        let (from, target) = match (reference(types, from), reference(types, target)) {
            (Some((shared, from)), Some((to, target)))
                if shared == to && (to == Mutable::Immut || may_write) =>
            {
                (from, target)
            }
            _ => (from, target),
        };
        !self.hides_base(from) && self.checker.base_of(from, span) == Some(target)
    }

    /// `#[noBaseCast]`: the type does not give its representation (GRAMMAR 2.10).
    fn hides_base(&self, r#type: TypeId) -> bool {
        let Type::Named { def, .. } = self.checker.thir.types().get(r#type) else {
            return false;
        };
        self.checker.item_of(*def).is_some_and(|item| {
            item.attributes
                .iter()
                .any(|attribute| &*attribute.name == "noBaseCast")
        })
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
        self.is_pointer(from) && address(to)
            || address(from) && (self.is_pointer(to) || self.is_box(to))
    }

    fn is_box(&self, r#type: TypeId) -> bool {
        matches!(self.checker.thir.types().get(r#type), Type::Pointer(_))
    }

    /// `T.lossy(x)` and `T.tryFrom(x)` between numbers (GRAMMAR 5.15, 5.21), or `None` when `name` is
    /// neither or `target` is no number.
    pub(super) fn conversion(
        &mut self,
        target: TypeId,
        name: &Ident,
        value: hir::ExpressionId,
        span: Span,
    ) -> Option<Typed> {
        let checked = match name.as_str() {
            "lossy" => false,
            "tryFrom" => true,
            _ => return None,
        };
        let to = match self.numeric(target) {
            Some(to) => to,
            // there is no `char.lossy`: the low bits need not be a `char`
            None if checked && self.is_char(target) => Numeric::Primitive(InternalType::Char),
            None => return None,
        };
        let typed = self.expression(value);
        let found = self.inference.decide(typed.1, &mut self.checker.thir);
        if found == TypeId::ERROR {
            return Some(self.error_node(span));
        }
        let from = match self.numeric(found) {
            Some(from) => from,
            None if self.is_char(found) => Numeric::Primitive(InternalType::Char),
            None => return Some(self.not_yet("this cast", span)),
        };
        let float = |numeric| matches!(numeric, Numeric::Primitive(it) if is_float(it));
        let c = |numeric| matches!(numeric, Numeric::C(_));
        // `std.ffi` converts its types to and from integers only (GRAMMAR 5.21)
        if float(from) && c(to) || c(from) && float(to) {
            return Some(self.not_yet("this conversion of a float", span));
        }
        let char = Numeric::Primitive(InternalType::Char);
        if from == char && float(to) || float(from) && to == char {
            return Some(self.not_yet("this conversion of a float", span));
        }
        let (operand, _) = self.operand(typed);
        let result = self.inference.known(target);
        Some(match checked {
            false => self.node(ExpressionKind::Cast(operand), span, result),
            true => {
                let option = self.checker.optional(target, span);
                let option = self.inference.known(option);
                let integer = match (float(from), float(to)) {
                    (true, false) => Some(to),
                    (false, true) => Some(from),
                    _ => None,
                };
                let below = integer.and_then(|integer| self.first_beyond(integer));
                self.node(ExpressionKind::TryCast { operand, below }, span, option)
            }
        })
    }

    /// The first power of two that the integer type `numeric` cannot hold on the target.
    fn first_beyond(&self, numeric: Numeric) -> Option<f64> {
        use InternalType as Int;

        let Numeric::Primitive(primitive) = numeric else {
            return None;
        };
        let fixed = self.checker.target.fixed_width(primitive);
        let bits = match fixed {
            Int::I8 | Int::U8 => 8,
            Int::I16 | Int::U16 => 16,
            Int::I32 | Int::U32 => 32,
            Int::I64 | Int::U64 => 64,
            Int::I128 | Int::U128 => 128,
            _ => return None,
        };
        let signed = matches!(fixed, Int::I8 | Int::I16 | Int::I32 | Int::I64 | Int::I128);
        Some(2f64.powi(bits - i32::from(signed)))
    }

    /// `char.(x)`: only a `u8` always is a `char` (GRAMMAR 5.15).
    fn check_cast_to_char(&mut self, from: TypeId, span: Span) {
        match self.numeric(from) {
            Some(Numeric::Primitive(InternalType::U8)) => {}
            Some(source) if !matches!(source, Numeric::Primitive(it) if is_float(it)) => {
                let kind = TypeFaultKind::LossyCast {
                    from: name(source),
                    to: InternalType::Char.as_str().into(),
                };
                self.fault(kind, span);
            }
            _ => self.unsupported("this cast", span),
        }
    }

    pub(super) fn is_char(&self, r#type: TypeId) -> bool {
        matches!(
            self.checker.thir.types().get(r#type),
            Type::Primitive(InternalType::Char)
        )
    }

    pub(super) fn numeric(&self, r#type: TypeId) -> Option<Numeric> {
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
        let mut from = self.inference.finish(from, &mut self.checker.thir);
        // a limited value goes out as its base
        if let Type::Limited { base, .. } = *self.checker.thir.types().get(from) {
            from = self.primitive(base);
        }
        if from == TypeId::ERROR || from == to {
            return;
        }
        // and the address back out of one
        if self.in_standard() && self.is_address_cast(from, to) {
            return;
        }
        if self.is_char(to) {
            return self.check_cast_to_char(from, span);
        }
        let out_of_char = self
            .is_char(from)
            .then_some(Numeric::Primitive(InternalType::Char));
        let (Some(source), Some(target)) = (out_of_char.or(self.numeric(from)), self.numeric(to))
        else {
            self.unsupported("this cast", span);
            return;
        };
        let float = |numeric| matches!(numeric, Numeric::Primitive(it) if is_float(it));
        // the grammar says nothing of a `char` and a float
        if out_of_char.is_some() && float(target) {
            self.unsupported("this cast", span);
            return;
        }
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
