//! `#[if(test)]` and `#![if(test)]` (GRAMMAR 5.11): what a build that is not for tests leaves out, before
//! anything reads it. `test` is the only condition there is so far.

use ast::{Attribute, AttributeTokenKind, Crate, File, StatementId, StatementKind};
use faults::Faultable;
use utils::collections::array::Arr;

use crate::{CompileFault, DriverFault, DriverFaultKind, Mode};

/// Takes out of `file` what `mode` does not build, and reports a condition that is not built.
pub(crate) fn leave_out(
    file: &mut File,
    krate: &mut Crate,
    mode: Mode,
    faults: &mut Vec<CompileFault>,
) {
    let mut conditions = Conditions { mode, faults };
    if !conditions.hold(&file.attributes) {
        file.imports = Arr::from_vec(Vec::new());
        file.items = Arr::from_vec(Vec::new());
        return;
    }
    let mut imports = file.imports.to_vec();
    imports.retain(|import| conditions.hold(&import.attributes));
    file.imports = Arr::from_vec(imports);
    file.items = conditions.items(krate, &file.items);
}

struct Conditions<'a> {
    mode: Mode,
    faults: &'a mut Vec<CompileFault>,
}

impl Conditions<'_> {
    /// Those of `items` that are built, each without the members that are not.
    fn items(&mut self, krate: &mut Crate, items: &[StatementId]) -> Arr<StatementId> {
        let mut built = Vec::with_capacity(items.len());
        for &item in items {
            if !self.hold(attributes_of(krate, item)) {
                continue;
            }
            let members = match &krate.statements().force_get(item).kind {
                StatementKind::Impl(declaration) => declaration.members.clone(),
                _ => Arr::from_vec(Vec::new()),
            };
            if !members.is_empty() {
                let members = self.items(krate, &members);
                let statement = krate.parts_mut().statements.force_get_mut(item);
                if let StatementKind::Impl(declaration) = &mut statement.kind {
                    declaration.members = members;
                }
            }
            built.push(item);
        }
        Arr::from_vec(built)
    }

    /// Whether every `if` among `attributes` holds. One that is not built holds, and is reported.
    fn hold(&mut self, attributes: &[Attribute]) -> bool {
        let mut holds = true;
        for attribute in attributes.iter().filter(|it| &*it.name == "if") {
            match is_test(attribute) {
                true => holds &= self.mode == Mode::Test,
                false => self.faults.push(
                    DriverFault::new_error(
                        DriverFaultKind::NotYetSupported(
                            "a condition other than `if(test)`".into(),
                        ),
                        attribute.span,
                    )
                    .into(),
                ),
            }
        }
        holds
    }
}

fn is_test(attribute: &Attribute) -> bool {
    matches!(
        attribute.arguments.as_deref(),
        Some([word]) if word.kind == AttributeTokenKind::Ident && &*word.text == "test"
    )
}

/// What is written in front of an item.
fn attributes_of(krate: &Crate, item: StatementId) -> &[Attribute] {
    match &krate.statements().force_get(item).kind {
        StatementKind::Declare(declare) => &declare.attributes,
        StatementKind::Struct(declaration) => &declaration.attributes,
        StatementKind::Enum(declaration) => &declaration.attributes,
        StatementKind::Trait(declaration) => &declaration.attributes,
        StatementKind::TypeAlias(declaration) => &declaration.attributes,
        StatementKind::Impl(declaration) => &declaration.attributes,
        StatementKind::ExternBlock(block) => &block.attributes,
        StatementKind::Function(function) => {
            &krate.functions().force_get(*function).signature.attributes
        }
        StatementKind::MemberType { item, .. } => attributes_of(krate, *item),
        _ => &[],
    }
}
