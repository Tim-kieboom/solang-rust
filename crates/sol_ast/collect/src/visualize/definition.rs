use ast::{Visibility, visualize::write_visibility};
use utils::visualize::{Visualize, Writer};

use super::Printer;
use crate::{DefKind, DefMap, Definition, SegmentKind};

impl<'a> Visualize<Printer<'a>> for Definition {
    fn visualize(&self, printer: &mut Printer<'a>) {
        let visibility = visibility_prefix(self.visibility);
        let name = &*self.name;
        let members = nested_members(printer.map, self);

        match self.kind {
            DefKind::Struct | DefKind::Union | DefKind::Enum => {
                let keyword = self.kind.name();
                if members.is_empty() {
                    printer.annotated(&format!("{visibility}{keyword} {name}()"), self);
                    return;
                }

                printer.annotated(&format!("{visibility}{keyword} {name}("), self);
                printer.indented(|printer| {
                    for member in &members {
                        let prefix = match member.kind {
                            // a variant is as visible as its declaration
                            DefKind::Variant => String::new(),
                            _ => visibility_prefix(member.visibility),
                        };
                        printer.newline();
                        printer.annotated(&format!("{prefix}{},", &*member.name), member);
                    }
                });
                printer.newline();
                printer.write(")");
            }
            DefKind::Trait => {
                if members.is_empty() {
                    printer.annotated(&format!("{visibility}trait {name} {{}}"), self);
                    return;
                }

                printer.annotated(&format!("{visibility}trait {name} {{"), self);
                printer.indented(|printer| {
                    for member in &members {
                        printer.newline();
                        printer.annotated(&format!("{}()", &*member.name), member);
                    }
                });
                printer.newline();
                printer.write("}");
            }
            DefKind::Function => printer.annotated(&format!("{visibility}{name}()"), self),
            DefKind::Constant | DefKind::Global => {
                printer.annotated(&format!("{visibility}const {name}"), self);
            }
            DefKind::TypeAlias | DefKind::AssociatedType => {
                printer.annotated(&format!("{visibility}type {name}"), self);
            }
            DefKind::Method | DefKind::TraitMethod => {
                let receiver = receiver(self);
                printer.annotated(&format!("{visibility}{receiver}::{name}()"), self);
            }
            DefKind::Cast => {
                let receiver = receiver(self);
                printer.annotated(&format!("{visibility}{receiver}::This.()"), self);
            }
            DefKind::Field | DefKind::Variant => {
                let receiver = receiver(self);
                printer.annotated(&format!("{receiver}::{name}"), self);
            }
            DefKind::ImplMethod => printer.annotated(&format!("{visibility}{name}()"), self),
            DefKind::Impl => {
                let receiver = printer
                    .map
                    .impl_target(self.id)
                    .map(|target| target.receiver_text.to_string())
                    .unwrap_or_default();
                let head = if receiver.is_empty() {
                    "impl".to_string()
                } else {
                    format!("{receiver}::impl")
                };
                if members.is_empty() {
                    printer.annotated(&format!("{head} {{}}"), self);
                    return;
                }

                printer.annotated(&format!("{head} {{"), self);
                printer.indented(|printer| {
                    for member in &members {
                        printer.newline();
                        let text = match member.kind {
                            DefKind::AssociatedType => format!("type {}", &*member.name),
                            _ => format!(
                                "{}{}()",
                                visibility_prefix(member.visibility),
                                &*member.name
                            ),
                        };
                        printer.annotated(&text, member);
                    }
                });
                printer.newline();
                printer.write("}");
            }
        }
    }
}

/// The members written inside the declaration of `parent`.
fn nested_members<'a>(map: &'a DefMap, parent: &Definition) -> Vec<&'a Definition> {
    map.members_of(parent.id)
        .iter()
        .filter_map(|id| map.definition(*id))
        .filter(|member| is_nested(map, member))
        .collect()
}

/// Fields, variants and trait methods are written inside the declaration they belong to.
pub(super) fn is_nested(map: &DefMap, definition: &Definition) -> bool {
    let nested_kind = matches!(
        definition.kind,
        DefKind::Field
            | DefKind::Variant
            | DefKind::TraitMethod
            | DefKind::AssociatedType
            | DefKind::ImplMethod
    );
    let parent_is_here = definition
        .parent
        .and_then(|parent| map.definition(parent))
        .is_some_and(|parent| parent.file == definition.file);
    nested_kind && parent_is_here
}

/// The type a member is written for, as the path has it: `Counter` for `app.Counter::reset`, `u8` for a method
/// that no type claimed. Empty for an impl block outside any type.
fn receiver(definition: &Definition) -> String {
    let segments = &definition.path.segments();
    match segments
        .len()
        .checked_sub(2)
        .and_then(|at| segments.get(at))
    {
        Some(segment) if segment.kind() != SegmentKind::Package => segment.name().to_string(),
        _ => String::new(),
    }
}

/// `pub `, `pub(crate) `, ... as the AST prints it, nothing for private.
fn visibility_prefix(visibility: Visibility) -> String {
    let mut writer = Writer::new();
    write_visibility(&mut writer, visibility);
    writer.finish()
}
