//! What functions, tables and texts are called in the LLVM code: as sol calls them, so that the code can be read
//! and a debugger shows them. LLVM keeps equal names apart with a number, so a name does not have to be unique.
//!
//! Functions of sol start with `sol.`, those the backend writes itself with `runtime.`: neither is a symbol of C.

use collect::{DefId, SegmentKind};
use mir::FunctionRef;
use mono::VTable;
use resolve::Crates;
use thir::{TypeId, TypeTable, visualize::write_type};
use utils::visualize::Writer;

/// How much of a text its name has.
const TEXT_LENGTH: usize = 24;

/// `sol.println<&str>`, `sol.Console.Sink.write`: the types and the trait around the function, without its
/// package.
pub(crate) fn function(crates: &Crates, types: &TypeTable, function: &FunctionRef) -> String {
    let mut name = "sol".to_string();
    for part in path(crates, function.function) {
        name.push('.');
        name.push_str(&part);
    }
    if function.callee == mir::Callee::Shim {
        name.push_str(".once");
    }
    if let Some(position) = function.default {
        name.push_str(&format!(".default{position}"));
    }
    if !function.generics.is_empty() {
        let arguments: Vec<_> = function
            .generics
            .iter()
            .map(|argument| type_name(crates, types, *argument))
            .collect();
        name.push_str(&format!("<{}>", arguments.join(", ")));
    }
    name
}

/// `vtable.Console.Sink`
pub(crate) fn table(crates: &Crates, types: &TypeTable, table: &VTable) -> String {
    let concrete = type_name(crates, types, table.concrete);
    let object = type_name(crates, types, table.object);
    let r#trait = object.strip_prefix("dyn ").unwrap_or(&object);
    format!("vtable.{concrete}.{trait}")
}

/// `text.hello_world`: the letters and digits the text starts with.
pub(crate) fn text(text: &str) -> String {
    if text == "\n" {
        return "text.newline".to_string();
    }
    let start: String = text.chars().take(TEXT_LENGTH).collect();
    let words: Vec<_> = start
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    match words.is_empty() {
        true => "text".to_string(),
        false => format!("text.{}", words.join("_")),
    }
}

/// The names from the outermost type or impl down to `def`.
fn path(crates: &Crates, def: DefId) -> Vec<String> {
    let Some(definition) = crates.definition(def) else {
        return vec!["missing".to_string()];
    };
    let mut parts = Vec::new();
    // a function declared in a body has the path of the definition around it, and its own name
    let segments = definition.path().segments();
    let around = &segments[..segments.len().saturating_sub(1)];
    for segment in around {
        match segment.kind() {
            SegmentKind::Package => {}
            SegmentKind::Impl => {
                let Some(target) = implementation(crates, def) else {
                    continue;
                };
                if parts.is_empty() {
                    parts.push(target.receiver_text().to_string());
                }
                parts.extend(target.traits().iter().filter_map(trait_name));
            }
            _ => parts.push(segment.name().to_string()),
        }
    }
    parts.push(definition.name().to_string());
    parts
}

/// The impl around `def`.
fn implementation(crates: &Crates, def: DefId) -> Option<&collect::ImplTarget> {
    let parent = crates.definition(def)?.parent()?;
    crates.get(parent.krate())?.impl_target(parent)
}

fn trait_name(r#trait: &ast::TypeNode) -> Option<String> {
    match &r#trait.kind {
        ast::TypeNodeKind::Custom(name) | ast::TypeNodeKind::Generic { name, .. } => {
            Some(name.to_string())
        }
        _ => None,
    }
}

fn type_name(crates: &Crates, types: &TypeTable, r#type: TypeId) -> String {
    let mut writer = Writer::new();
    write_type(&mut writer, types, crates, r#type);
    writer.finish().trim_end().to_string()
}
