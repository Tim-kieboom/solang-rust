//! `a[i]` on `[dyn]T` and on a slice: the element behind what the `index` method of the array gives, or
//! `indexMut` where the element is changed, and for a slice the functions of `std` that do the same. `a[x..y]`
//! is a part of either, or of a `str`, which `std` cuts too. Other types have it through `Index` and `IndexMut`, whose type argument is not typed yet.

use ast::{Mutable, RangeKind};
use collect::DefId;
use thir::{ExpressionId, ExpressionKind, Type, TypeId};
use utils::span::Span;
use vocab::Literal;

use super::{BodyChecker, Typed};
use crate::infer::Variable;

/// An `a[i]` that reads, until something turns out to change the element.
pub(super) struct Indexed {
    /// the array, behind every reference, and its type; or the slice
    target: ExpressionId,
    of: Of,
    index: Index,
}

/// What is between the brackets.
#[derive(Clone)]
enum Index {
    One(hir::Argument, Typed),
    /// the start, the end, whether there is none, and whether the range takes it
    Range([Typed; 4]),
}

#[derive(Clone, Copy)]
enum Of {
    Array(TypeId),
    /// with the type of the slice, and whether it may be written through
    Slice(Variable, Mutable),
    /// a `str`, of which only a part is taken
    Text(TypeId),
    /// a `[N]T`, with its type and what it holds, which is used as its slice
    Fixed(Variable, Variable),
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    pub(super) fn index(
        &mut self,
        target: hir::ExpressionId,
        index: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let (target, variable) = self.expression(target);
        let source = self.source;
        let index = match source.expression(index).kind {
            hir::ExpressionKind::Range { start, end, kind } => {
                Index::Range(self.bounds((start, end), kind, span))
            }
            _ => {
                let value = self.expression(index);
                let argument = hir::Argument {
                    name: None,
                    value: index,
                };
                Index::One(argument, value)
            }
        };
        let (target, of) = if let Some(((target, variable), mutable)) =
            self.as_slice(target, variable)
        {
            (target, Of::Slice(variable, mutable))
        } else if let Some(((target, variable), element)) = self.as_fixed_array(target, variable) {
            (target, Of::Fixed(variable, element))
        } else {
            let (target, base) = self.dereferenced(target, variable);
            if base == TypeId::ERROR {
                return self.error_node(span);
            }
            let str = self.checker.language.str;
            let of = match self.checker.thir.types().get(base) {
                Type::Named { def, .. }
                    if Some(*def) == str && matches!(index, Index::Range(_)) =>
                {
                    Of::Text(base)
                }
                _ => Of::Array(base),
            };
            (target, of)
        };
        let indexed = Indexed { target, of, index };
        let Some((call, element)) = self.element(&indexed, false, span) else {
            return self.error_node(span);
        };
        let (place, element) = self.node(ExpressionKind::Dereference(call), span, element);
        self.indexed.insert(place, indexed);
        (place, element)
    }

    /// Makes each `a[i]` that `place` is part of a call of `indexMut`, where the array itself may be changed.
    pub(super) fn make_mutable(&mut self, place: ExpressionId) {
        match self.body.expression(place).kind {
            ExpressionKind::Field { target, .. } => self.make_mutable(target),
            ExpressionKind::Dereference(operand) if self.owned.contains(&place) => {
                self.make_mutable(operand);
            }
            ExpressionKind::Dereference(_) => {
                if self.make_deref_mutable(place) {
                    return;
                }
                let Some(indexed) = self.indexed.remove(&place) else {
                    return;
                };
                let changeable = match indexed.of {
                    Of::Array(_) | Of::Fixed(..) => {
                        self.make_mutable(indexed.target);
                        self.is_mutable_place(indexed.target)
                    }
                    // what a slice refers to is changed through it, wherever it is kept
                    Of::Slice(_, mutable) => mutable.is_mut(),
                    Of::Text(_) => false,
                };
                if !changeable {
                    return;
                }
                let span = self.body.expression(place).span;
                if let Some((call, _)) = self.element(&indexed, true, span) {
                    self.body.set_dereferenced(place, call);
                }
            }
            _ => (),
        }
    }

    /// What a range between brackets gives to `std`: a missing start is zero.
    fn bounds(
        &mut self,
        (start, end): (Option<hir::ExpressionId>, Option<hir::ExpressionId>),
        kind: RangeKind,
        span: Span,
    ) -> [Typed; 4] {
        let to_end = end.is_none();
        let [start, end] = [start, end].map(|bound| match bound {
            Some(bound) => self.expression(bound),
            None => self.literal(&Literal::Uint(0), span),
        });
        let to_end = self.literal(&Literal::Bool(to_end), span);
        let inclusive = self.literal(&Literal::Bool(kind == RangeKind::Inclusive), span);
        [start, end, to_end, inclusive]
    }

    pub(super) fn array_method(&mut self, base: TypeId, name: &str) -> Option<DefId> {
        match self.checker.thir.types().get(base) {
            Type::Named { def, .. } if Some(*def) == self.checker.language.dyn_array => {
                self.checker.method(base, name).flatten()
            }
            _ => None,
        }
    }

    /// The call that gives a reference to what `indexed` names, `&mut` where it is `changed`, and the type
    /// of that: an element, or the part of a range.
    fn element(
        &mut self,
        indexed: &Indexed,
        changed: bool,
        span: Span,
    ) -> Option<(ExpressionId, Variable)> {
        let target = indexed.target;
        let (call, reference) = match (indexed.of, &indexed.index) {
            (Of::Array(base), Index::One(argument, value)) => {
                let name = if changed { "indexMut" } else { "index" };
                let Some(method) = self.array_method(base, name) else {
                    self.cannot_index(span);
                    return None;
                };
                self.call_method(
                    method,
                    (target, base),
                    &[],
                    (std::slice::from_ref(argument), Some(&[*value])),
                    span,
                )
            }
            (Of::Array(base), Index::Range(bounds)) => {
                let mutable = if changed {
                    Mutable::Mut
                } else {
                    Mutable::Immut
                };
                let variable = self.inference.known(base);
                let Some(slice) = self.slice_of_array(target, variable, mutable, span) else {
                    self.cannot_index(span);
                    return None;
                };
                let items = self.checker.language.slice?;
                let function = if changed {
                    items.range_mut
                } else {
                    items.range
                };
                self.range_of(function, slice, bounds, span)
            }
            (Of::Slice(variable, mutable), index) => {
                self.slice_element((target, variable), mutable, index, changed, span)?
            }
            (Of::Fixed(variable, element), index) => {
                let mutable = if changed {
                    Mutable::Mut
                } else {
                    Mutable::Immut
                };
                let slice = self.slice_of_fixed((target, variable), element, mutable, span);
                self.slice_element(slice, mutable, index, changed, span)?
            }
            (Of::Text(base), Index::Range(bounds)) => {
                let items = self.checker.language.slice?;
                let reference = self.checker.thir.intern(Type::Reference {
                    mutable: Mutable::Immut,
                    inner: base,
                });
                let kind = ExpressionKind::Reference {
                    mutable: Mutable::Immut,
                    operand: target,
                };
                let text = self.typed(kind, span, reference);
                self.range_of(items.str_range, text, bounds, span)
            }
            (Of::Text(_), Index::One(..)) => return None,
        };
        let (_, element) = self
            .inference
            .reference(reference, self.checker.thir.types())?;
        Some((call, element))
    }

    fn slice_element(
        &mut self,
        slice: Typed,
        mutable: Mutable,
        index: &Index,
        changed: bool,
        span: Span,
    ) -> Option<Typed> {
        let items = self.checker.language.slice?;
        let slice = if changed {
            slice
        } else {
            self.shared_slice(slice, mutable)
        };
        Some(match index {
            Index::One(_, value) => {
                let function = if changed {
                    items.index_mut
                } else {
                    items.index
                };
                self.standard_call(function, &[slice, *value], span)
            }
            Index::Range(bounds) => {
                let function = if changed {
                    items.range_mut
                } else {
                    items.range
                };
                self.range_of(function, slice, bounds, span)
            }
        })
    }

    fn range_of(
        &mut self,
        function: DefId,
        whole: Typed,
        &[start, end, to_end, inclusive]: &[Typed; 4],
        span: Span,
    ) -> Typed {
        self.standard_call(function, &[whole, start, end, to_end, inclusive], span)
    }

    fn cannot_index(&mut self, span: Span) {
        self.unsupported("indexing anything but a `[dyn]T` or a slice", span);
    }
}
