//! Which types run something when a value of them goes away (GRAMMAR 5.16).

use std::collections::HashSet;

use ast::ArrayKind;
use thir::{Type, TypeId};

use crate::Checker;

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Whether `r#type` has an impl of `Drop`.
    pub(crate) fn has_drop(&mut self, r#type: TypeId) -> bool {
        // a language item that is missing is reported where `std` is read
        self.language
            .drop
            .is_some_and(|drop| r#type != TypeId::ERROR && self.satisfies(r#type, drop))
    }

    /// Whether dropping a value of `r#type` may run something: it has `Drop`, holds what does, or is a type
    /// parameter that may stand for one.
    pub(crate) fn needs_drop(&mut self, r#type: TypeId) -> bool {
        self.needs_drop_in(r#type, &mut HashSet::new(), &mut false)
    }

    /// Whether `r#type` needs a drop, where `seen` were looked at on the way here; `cut` is set where a type is
    /// met again. An answer is kept where it does not depend on that: `true`, or one that cut nothing short.
    fn needs_drop_in(
        &mut self,
        r#type: TypeId,
        seen: &mut HashSet<TypeId>,
        cut: &mut bool,
    ) -> bool {
        if let Some(&known) = self.drop_needed.get(&r#type) {
            return known;
        }
        let before = std::mem::replace(cut, false);
        let answer = self.needs_drop_anew(r#type, seen, cut);
        if (answer || !*cut) && self.is_settled(r#type) {
            self.drop_needed.insert(r#type, answer);
        }
        *cut |= before;
        answer
    }

    fn needs_drop_anew(
        &mut self,
        r#type: TypeId,
        seen: &mut HashSet<TypeId>,
        cut: &mut bool,
    ) -> bool {
        let Some(auto_clone) = self.language.auto_clone else {
            return false;
        };
        // a type that is met again holds nothing that was not looked at already
        if !seen.insert(r#type) {
            *cut = true;
            return false;
        }
        if self.satisfies(r#type, auto_clone) {
            return false;
        }
        if matches!(self.thir.types().get(r#type), Type::Named { .. }) && self.has_drop(r#type) {
            return true;
        }
        // a `[]T` and a `*T` own their memory, whatever is in it
        if let Type::Array {
            kind: ArrayKind::NoLen,
            ..
        }
        | Type::Pointer(_) = self.thir.types().get(r#type)
        {
            return true;
        }
        let parts = match self.thir.types().get(r#type) {
            Type::Parameter { .. } | Type::Associated { .. } | Type::Opaque { .. } => return true,
            Type::Tuple(parts) => parts.iter().copied().collect(),
            Type::Array {
                kind: ArrayKind::Unsized,
                ..
            } => Vec::new(),
            Type::Array { element, .. } | Type::Counted { element, .. } => vec![*element],
            Type::Named { .. } => self.parts(r#type),
            _ => Vec::new(),
        };
        parts
            .into_iter()
            .any(|part| self.needs_drop_in(part, seen, cut))
    }
}
