//! What the types of other crates hold. The THIR keeps the items of the crate that is checked, but the size of
//! `&str` or of a struct of `std` is in another crate, so each such type that was named here is recorded too.

use std::collections::HashSet;

use collect::DefId;
use hir::ItemKind;
use thir::{Type, TypeId};

use crate::{Checker, traits::names_of};

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Records the structs and `distinct` types of other crates that the types of this one name, and those that
    /// these hold in turn. Run it once everything else is typed.
    pub(crate) fn record_foreign_shapes(&mut self) {
        let krate = self.thir.krate();
        let mut seen = HashSet::new();
        loop {
            let types = self.thir.types();
            let found: Vec<DefId> = types
                .ids()
                .filter_map(|id| match types.get(id) {
                    Type::Named { def, .. } if def.krate() != krate && !seen.contains(def) => {
                        Some(*def)
                    }
                    _ => None,
                })
                .collect();
            if found.is_empty() {
                return;
            }
            // recording one can name more types, which the next round finds
            for def in found {
                seen.insert(def);
                if let Some(shape) = self.shape_of(def) {
                    self.thir.insert_foreign(def, shape);
                }
            }
        }
    }

    /// What `def` of another crate holds. What cannot be typed of it is not this crate's fault: it becomes
    /// the wrong type.
    fn shape_of(&mut self, def: DefId) -> Option<thir::Item> {
        let item = self.item_of(def)?;
        match &item.kind {
            ItemKind::Struct(declaration) => {
                let structure = self.structure_of(def).unwrap_or_else(|| thir::Struct {
                    generics: Default::default(),
                    fields: declaration
                        .fields
                        .iter()
                        .map(|field| thir::Field {
                            name: field.name.clone(),
                            r#type: TypeId::ERROR,
                        })
                        .collect::<Vec<_>>()
                        .into(),
                });
                Some(thir::Item::Struct(structure))
            }
            ItemKind::Enum(_) => self.enum_of(def).map(thir::Item::Enum),
            ItemKind::Alias(alias) => {
                let reported = self.faults.len();
                let target = self.alias_target(def, item.span);
                self.faults.truncate(reported);
                Some(thir::Item::Alias(thir::Alias {
                    alias: alias.alias,
                    generics: names_of(&alias.generics),
                    r#type: target,
                }))
            }
            _ => None,
        }
    }
}
