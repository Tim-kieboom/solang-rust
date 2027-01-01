//! Ranges, and the two calls that lowering makes of a `for` loop over items: `IntoIterator.intoIter(x)`
//! and `Iterator.next(&mut iterator)` (GRAMMAR 5.5, 5.9).
//!
//! What is an `Iterator` is looped over itself, and anything else by the `intoIter` of its impl of
//! `IntoIterator`. A `T` that only has the bound is not looped over yet: the trait returns an `impl`.

use ast::{ArrayKind, CrateId, Mutable, RangeKind};
use hir::{LanguageItem, Resolution};
use thir::{Argument, ExpressionKind, Type, TypeId};
use utils::collections::array::Arr;
use utils::span::Span;
use vocab::Literal;

use super::{BodyChecker, Typed, facts::Asker};
use crate::fault::TypeFaultKind;
use crate::infer::{Shape, Variable, View};

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(CrateId) -> Option<&'a hir::Hir>,
{
    /// `start..end` and `start..=end`: the struct of `std` that holds both.
    pub(super) fn range(
        &mut self,
        start: Option<hir::ExpressionId>,
        end: Option<hir::ExpressionId>,
        kind: RangeKind,
        span: Span,
    ) -> Typed {
        let (Some(start), Some(end)) = (start, end) else {
            if start.is_none() && end.is_none() && kind == RangeKind::Exclusive {
                return self.full_range(span);
            }
            return self.not_yet("a range without both ends", span);
        };
        let start = self.expression(start);
        let end = self.expression(end);
        self.between(start, end, kind, span)
    }

    /// `..`: the struct of `std` without fields.
    fn full_range(&mut self, span: Span) -> Typed {
        let Some(def) = self.checker.language.range_full else {
            return self.not_yet("a range", span);
        };
        let result = self.own_type(def, &[]);
        let result = self.instantiate(result, &[]);
        let kind = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::new(),
            base: None,
        };
        self.node(kind, span, result)
    }

    /// An integer where the items are asked for counts from zero up to it (GRAMMAR 5.7).
    fn counted_up(&mut self, end: Typed, span: Span) -> Typed {
        let zero = self.literal(&Literal::Int(0), span);
        self.between(zero, end, RangeKind::Exclusive, span)
    }

    fn between(
        &mut self,
        (start, of): Typed,
        (end, other): Typed,
        kind: RangeKind,
        span: Span,
    ) -> Typed {
        let language = &self.checker.language;
        let def = match kind {
            RangeKind::Exclusive => language.range,
            RangeKind::Inclusive => language.range_inclusive,
        };
        let Some((def, fields)) = def.and_then(|def| Some((def, self.checker.structure_of(def)?)))
        else {
            return self.not_yet("a range", span);
        };

        let at = self.body.expression(end).span;
        self.coerce(other, of, Asker::Nothing, at);
        let parameters = self.type_variables(fields.generics.len());
        if let Some(&element) = parameters.first() {
            self.coerce(of, element, Asker::Nothing, span);
        }
        let own = self.own_type(def, &fields.generics);
        let result = self.instantiate(own, &parameters);

        let mut values = vec![start, end];
        // no end has been given yet
        if kind == RangeKind::Inclusive {
            values.push(self.literal(&Literal::Bool(false), span).0);
        }
        let values = values.into_iter().enumerate();
        let kind = ExpressionKind::Struct {
            r#struct: def,
            fields: Arr::from_vec(
                values
                    .map(|(index, value)| {
                        let name = fields.fields[index].name.clone();
                        Argument { index, name, value }
                    })
                    .collect(),
            ),
            base: None,
        };
        self.node(kind, span, result)
    }

    /// `IntoIterator.intoIter(collection)`: the collection itself, which has to be an iterator, or what a
    /// `[dyn]T` gives.
    pub(super) fn loop_iterator(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        let [collection] = arguments else {
            return self.unchecked_call(arguments, span);
        };
        let collection = self.expression(collection.value);
        self.iterator_of(collection)
    }

    /// What a `for` loop over `value` asks for its items.
    fn iterator_of(&mut self, (value, variable): Typed) -> Typed {
        // deciding it now would make it `int`, before the body has said which integer it counts
        if self.undecided_range(variable).is_some() {
            return (value, variable);
        }
        if matches!(self.inference.view(variable), View::Integer) {
            let at = self.body.expression(value).span;
            return self.counted_up((value, variable), at);
        }
        let r#type = self.inference.decide(variable, &mut self.checker.thir);
        if r#type == TypeId::ERROR {
            return (value, variable);
        }
        let at = self.body.expression(value).span;
        if matches!(
            self.checker.thir.types().get(r#type),
            Type::Primitive(primitive) if crate::infer::is_integer(*primitive)
        ) {
            return self.counted_up((value, variable), at);
        }
        if let Some(((slice, found), mutable)) = self.as_slice(value, variable) {
            return self.slice_iterator((slice, found), mutable, at);
        }
        if self.is_dyn_array(r#type) {
            return self.array_iterator(value, variable, at);
        }
        if let Some(mutable) = self.borrowed_as(variable)
            && let Some((array, element)) = self.as_fixed_array(value, variable)
        {
            let slice = self.slice_of_fixed(array, element, mutable, at);
            return self.slice_iterator(slice, mutable, at);
        }
        if self.is_array(r#type) {
            return self.not_yet("a loop over the items of this array", at);
        }
        // `&mut iterator` goes on where the loop stops
        let iterator = match self.checker.thir.types().get(r#type) {
            Type::Reference { mutable, inner } if mutable.is_mut() => *inner,
            _ => r#type,
        };
        let Some(r#trait) = self.checker.language.iterator else {
            return self.not_yet("a loop over items", at);
        };
        if !self.checker.satisfies(iterator, r#trait) {
            if let Some(items) = self.items_of(value, variable, r#type, at) {
                return items;
            }
            let name = self.checker.name_of(r#trait);
            let r#type = self.type_name(r#type).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, at);
            return self.error_node(at);
        }
        (value, variable)
    }

    /// The iterator that a value that is none itself gives: that of `intoIter`, which takes it. What is
    /// behind a `&` has no impl of its own, so a collection of `std` gives what its `iter` does, as an array.
    fn items_of(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        r#type: TypeId,
        span: Span,
    ) -> Option<Typed> {
        let into_iterator = self.checker.language.into_iterator?;
        let (receiver, base, method) = match self.borrowed_as(variable) {
            Some(mutable) => {
                let (receiver, base) = self.dereferenced(value, variable);
                let Type::Named { def, .. } = *self.checker.thir.types().get(base) else {
                    return None;
                };
                if mutable.is_mut()
                    || !self.checker.is_standard(def.krate())
                    || !self.checker.satisfies(base, into_iterator)
                {
                    return None;
                }
                let method = self.checker.method(base, "iter").flatten()?;
                (receiver, base, method)
            }
            None => {
                let method = self
                    .checker
                    .impl_method(r#type, into_iterator, "intoIter")?;
                (value, r#type, method)
            }
        };
        let items = self.call_method(method, (receiver, base), &[], (&[], Some(&[])), span);
        let found = self.inference.decide(items.1, &mut self.checker.thir);
        let r#trait = self.checker.language.iterator?;
        if found != TypeId::ERROR && !self.checker.satisfies(found, r#trait) {
            let name = self.checker.name_of(r#trait);
            let r#type = self.type_name(found).into();
            self.fault(TypeFaultKind::BoundNotMet { name, r#type }, span);
            return Some(self.error_node(span));
        }
        Some(items)
    }

    /// `Iterator.enumerate(iterator)`, which lowering makes of a `for` loop with two names: the index and the
    /// element. Over a map they are the key and the value.
    pub(super) fn enumerated(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        let [iterator] = arguments else {
            return self.unchecked_call(arguments, span);
        };
        let Some([collection]) = self.looped(iterator.value) else {
            return self.unchecked_call(arguments, span);
        };
        let collection = self.expression(collection.value);
        let pairs = self.is_map(collection.1);
        let (value, variable) = self.iterator_of(collection);
        // an item of a map is a pair already, which the two names take apart
        if pairs {
            return (value, variable);
        }
        let Some(function) = self.checker.language.enumerate else {
            return self.not_yet("a loop over items with an index", span);
        };
        // the items of a range are the integer it counts, which is an `int` when nothing has said
        match self.inference.decide(variable, &mut self.checker.thir) {
            TypeId::ERROR => self.error_node(span),
            _ => self.standard_call(function, &[(value, variable)], span),
        }
    }

    /// What is looped over, where `iterator` is the `intoIter` call of a `for` loop.
    fn looped(&self, iterator: hir::ExpressionId) -> Option<&'a [hir::Argument]> {
        let source = self.source;
        let hir::ExpressionKind::Call { callee, arguments } = &source.expression(iterator).kind
        else {
            return None;
        };
        let hir::ExpressionKind::Path(path) = &source.expression(*callee).kind else {
            return None;
        };
        let into_iter = Resolution::Language(LanguageItem::IntoIteratorIntoIter);
        (path.resolution == into_iter).then_some(arguments)
    }

    /// Whether `variable` is a `Map` or a `SortedMap`, or a reference to one, whose two names in a loop are
    /// the key and the value.
    fn is_map(&mut self, mut variable: Variable) -> bool {
        while let Some((_, inner)) = self
            .inference
            .reference(variable, self.checker.thir.types())
        {
            variable = inner;
        }
        let maps = [self.checker.language.map, self.checker.language.sorted_map];
        self.inference
            .named(variable, self.checker.thir.types())
            .is_some_and(|(def, _)| maps.contains(&Some(def)))
    }

    /// Whether `r#type` is a `[dyn]T`, or a reference to one.
    fn is_dyn_array(&self, r#type: TypeId) -> bool {
        match self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => self.is_dyn_array(*inner),
            Type::Named { def, .. } => self.checker.language.dyn_array == Some(*def),
            _ => false,
        }
    }

    /// The iterator of a `[dyn]T`: that of its slice when it is borrowed, and `intoIter` of the array
    /// itself, which takes it.
    fn array_iterator(
        &mut self,
        value: thir::ExpressionId,
        variable: Variable,
        span: Span,
    ) -> Typed {
        if let Some(mutable) = self.borrowed_as(variable) {
            return match self.slice_of_array(value, variable, mutable, span) {
                Some(slice) => self.slice_iterator(slice, mutable, span),
                None => self.not_yet("a loop over the items of this array", span),
            };
        }
        let (receiver, base) = self.dereferenced(value, variable);
        let Some(method) = self.array_method(base, "intoIter") else {
            return self.not_yet("a loop over the items of this array", span);
        };
        self.call_method(method, (receiver, base), &[], (&[], Some(&[])), span)
    }

    /// How what is behind the references of `variable` is reached, if it has any.
    fn borrowed_as(&mut self, variable: Variable) -> Option<Mutable> {
        let mut borrowed = None;
        let mut referred = variable;
        while let Some((mutable, inner)) = self
            .inference
            .reference(referred, self.checker.thir.types())
        {
            // behind one `&`, it is only read
            if borrowed.is_none_or(|it: Mutable| it.is_mut()) {
                borrowed = Some(mutable);
            }
            referred = inner;
        }
        borrowed
    }

    pub(super) fn slice_iterator(&mut self, slice: Typed, mutable: Mutable, span: Span) -> Typed {
        let Some(items) = self.checker.language.slice else {
            return self.not_yet("a loop over the items of this array", span);
        };
        let function = if mutable.is_mut() {
            items.iter_mut
        } else {
            items.iter
        };
        self.standard_call(function, &[slice], span)
    }

    /// Whether `r#type` is an array, or a reference to one.
    fn is_array(&self, r#type: TypeId) -> bool {
        match self.checker.thir.types().get(r#type) {
            Type::Reference { inner, .. } => self.is_array(*inner),
            Type::Array { kind, .. } => matches!(kind, ArrayKind::Unsized | ArrayKind::Fixed(_)),
            Type::Named { def, .. } => {
                let language = &self.checker.language;
                [language.dyn_array, language.fixed_array].contains(&Some(*def))
            }
            _ => false,
        }
    }

    /// `Iterator.next(&mut iterator)`: the `next` of the trait, also for a type that has a method of its
    /// own with that name.
    pub(super) fn next_item(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        let [iterator] = arguments else {
            return self.unchecked_call(arguments, span);
        };
        let (value, variable) = self.expression(iterator.value);
        if let Some((range, element)) = self.undecided_range(variable) {
            return self.next_number(value, range, element, span);
        }
        let (receiver, base) = self.dereferenced(value, variable);
        let Some(r#trait) = self.checker.language.iterator else {
            return self.error_node(span);
        };
        if base == TypeId::ERROR {
            return self.error_node(span);
        }
        let method = match self.checker.thir.types().get(base) {
            // picked by monomorphization, or from the object's table
            Type::Parameter { .. } | Type::Dyn { .. } | Type::Opaque { .. } => {
                self.checker.trait_members(r#trait, "next").first().copied()
            }
            _ => self.checker.impl_method(base, r#trait, "next"),
        };
        let Some(method) = method else {
            // the impl has no `next`, which is said at the impl
            return self.error_node(span);
        };
        self.call_method(method, (receiver, base), &[], (&[], Some(&[])), span)
    }

    /// The range behind `variable` and what it counts, when that is still any integer.
    fn undecided_range(&mut self, mut variable: Variable) -> Option<(Variable, Variable)> {
        while let Some((_, inner)) = self
            .inference
            .reference(variable, self.checker.thir.types())
        {
            variable = inner;
        }
        let (def, arguments) = self.inference.named(variable, self.checker.thir.types())?;
        let language = &self.checker.language;
        if ![language.range, language.range_inclusive].contains(&Some(def)) {
            return None;
        }
        let &element = arguments.first()?;
        matches!(self.inference.view(element), View::Integer).then_some((variable, element))
    }

    /// `next` of a range whose integer is not known yet: the trait's, and monomorphization picks the impl
    /// once the body has decided. `iterator` is the `&mut` to the range.
    fn next_number(
        &mut self,
        iterator: thir::ExpressionId,
        range: Variable,
        element: Variable,
        span: Span,
    ) -> Typed {
        let next = self.checker.language.iterator.and_then(|r#trait| {
            let next = *self.checker.trait_members(r#trait, "next").first()?;
            Some((next, self.signature(next, span)?))
        });
        let (Some((next, signature)), Some(option)) = (next, self.checker.language.option) else {
            return self.error_node(span);
        };
        let parameters = self.type_variables(signature.generics.len());
        if let Some(this) = signature.receiver {
            let this = self.instantiate(this, &parameters);
            self.coerce(range, this, Asker::Nothing, span);
        }
        let item = self
            .inference
            .structure(Shape::Named(option), vec![element]);
        let kind = ExpressionKind::Call {
            function: next,
            generics: Default::default(),
            receiver: Some(iterator),
            arguments: Default::default(),
        };
        let typed = self.node(kind, span, item);
        let bounds = signature.bounds.to_vec();
        self.generic_call(typed.0, next, parameters, bounds, Vec::new());
        typed
    }
}
