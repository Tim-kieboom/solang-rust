//! Which trait method an operator calls (GRAMMAR 5.15, O143): `std` says it with `#[operator("..")]`.

use std::collections::{HashMap, HashSet};

use collect::DefId;
use hir::ItemKind;

use crate::{Checker, STANDARD_CRATE, TypeFaultKind, traits::Container};

/// The attribute that binds an operator to a method.
const ATTRIBUTE: &str = "operator";

/// The operators that can be bound. Prefix `-` is left out: it has the token of the binary one (TODO.md).
const TOKENS: [&str; 30] = [
    "+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", "!", "==", "!=", "<", "<=", ">",
    ">=", "+=", "-=", "*=", "/=", "%=", "**=", "&=", "|=", "^=", "<<=", ">>=", "[]",
];

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The method that `token` calls.
    pub(crate) fn operator_method(&mut self, token: &str) -> Option<DefId> {
        if self.operators.is_none() {
            self.operators = Some(self.bound_operators());
        }
        self.operators.as_ref()?.get(token).copied()
    }

    fn bound_operators(&self) -> HashMap<String, DefId> {
        let mut bound = HashMap::new();
        let standard = self
            .program
            .crates
            .iter()
            .find(|map| &**map.crate_name() == STANDARD_CRATE);
        let Some(hir) = standard.and_then(|map| (self.hir_of)(map.krate())) else {
            return bound;
        };
        let mut items: Vec<_> = hir.items().collect();
        items.sort_by_key(|item| item.def);
        for item in items {
            if let Some(token) = token_of(item)
                && matches!(self.container(item.def), Some(Container::Trait(_)))
            {
                bound.entry(token).or_insert(item.def);
            }
        }
        bound
    }

    /// Only `std` says which items the compiler needs.
    pub(crate) fn lang_markers(&mut self) {
        let krate = self.thir.krate();
        let standard = self
            .program
            .crates
            .get(krate)
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE);
        let Some(hir) = (self.hir_of)(krate) else {
            return;
        };
        if standard {
            return;
        }
        let mut items: Vec<_> = hir.items().collect();
        items.sort_by_key(|item| item.def);
        for item in items {
            let marked = |name| item.attributes.iter().any(|it| &*it.name == name);
            if marked("lang") {
                self.report(TypeFaultKind::LangItemOutsideStd, item.span);
            }
            if marked("capability") {
                self.report(TypeFaultKind::CapabilityAttribute, item.span);
            }
        }
    }

    /// The faults of the `#[operator]`s of the crate that is checked.
    pub(crate) fn operator_bindings(&mut self) {
        let krate = self.thir.krate();
        let standard = self
            .program
            .crates
            .get(krate)
            .is_some_and(|map| &**map.crate_name() == STANDARD_CRATE);
        let Some(hir) = (self.hir_of)(krate) else {
            return;
        };
        let mut items: Vec<_> = hir.items().collect();
        items.sort_by_key(|item| item.def);
        let mut seen = HashSet::new();
        for item in items {
            let binds = item
                .attributes
                .iter()
                .any(|attribute| &*attribute.name == ATTRIBUTE);
            if !binds {
                continue;
            }
            let kind = if !standard {
                TypeFaultKind::OperatorOutsideStd
            } else if !matches!(item.kind, ItemKind::Function(_))
                || !matches!(self.container(item.def), Some(Container::Trait(_)))
            {
                TypeFaultKind::OperatorNotOnTraitMethod
            } else {
                match token_of(item) {
                    Some(token) if TOKENS.contains(&token.as_str()) => {
                        if seen.insert(token.clone()) {
                            continue;
                        }
                        let token = token.as_str().into();
                        TypeFaultKind::DuplicateOperator { token }
                    }
                    token => {
                        let token = token.map_or_else(Box::default, |token| token.as_str().into());
                        TypeFaultKind::UnknownOperator { token }
                    }
                }
            };
            self.report(kind, item.span);
        }
    }
}

/// The text between the quotes of `#[operator("..")]`.
fn token_of(item: &hir::Item) -> Option<String> {
    let attribute = item
        .attributes
        .iter()
        .find(|attribute| &*attribute.name == ATTRIBUTE)?;
    match attribute.arguments.as_deref()? {
        [token] => Some(token.text.strip_prefix('"')?.strip_suffix('"')?.to_string()),
        _ => None,
    }
}
