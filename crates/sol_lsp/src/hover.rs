//! The type of what is at a place: a local, a binding of a pattern or an expression of a typed body.

use std::path::Path;

use ast::CrateId;
use collect::DefId;
use compiler::Compiler;
use serde_json::{Value, json};
use thir::{Item, Thir};
use utils::span::Span;
use utils::visualize::Writer;

use crate::position;
use crate::search::{self, Found, Target};

/// The answer to a hover at `line` and `character` of the file `path`, `null` when there is nothing to say.
pub(crate) fn hover(
    compiler: &Compiler,
    krate: CrateId,
    path: &Path,
    line: usize,
    character: usize,
) -> Value {
    answer(compiler, krate, path, line, character).unwrap_or(Value::Null)
}

fn answer(
    compiler: &Compiler,
    krate: CrateId,
    path: &Path,
    line: usize,
    character: usize,
) -> Option<Value> {
    let sources = compiler.ast_context().sources();
    let (file, _) = sources.iter().find(|(_, known)| &***known == path)?;
    let text = sources.text(file)?;
    let thir = compiler.crate_data(krate)?.thir();
    let at = position::to_span(text, line, character);
    let found = search::at(compiler, krate, file, text, at)?;
    let word = position::word_at(text, at);
    // on the name of what a call calls, the whole signature says more than what the call gives
    let function = match found.target {
        Some(Target::Call(function)) => Some(function),
        _ => None,
    };
    let signature = function.zip(word).and_then(|(function, (span, word))| {
        let shown = signature_of(compiler, thir, function, &word)?;
        Some((Span { path: file, ..span }, shown))
    });
    let (span, shown) = match signature {
        Some(signature) => signature,
        None => (found.span, type_of(compiler, thir, found)?),
    };
    Some(json!({
        "contents": {"kind": "markdown", "value": format!("```sol\n{shown}\n```")},
        "range": position::range_of(text, span),
    }))
}

/// `name type`, or only the type.
fn type_of(compiler: &Compiler, thir: &Thir, found: Found) -> Option<String> {
    let mut writer = Writer::new();
    thir::visualize::write_type(&mut writer, thir.types(), compiler.crates(), found.r#type?);
    let r#type = writer.finish();
    // the fault that says why is among the diagnostics
    if r#type.contains("<error>") {
        return None;
    }
    Some(match found.name {
        Some(name) => format!("{name} {type}"),
        None => r#type,
    })
}

/// The signature of `function`, when it is called `name`: of this crate's record of it, or of its own crate.
fn signature_of(compiler: &Compiler, thir: &Thir, function: DefId, name: &str) -> Option<String> {
    let own = thir.shape(function).map(|item| (thir, item));
    let (thir, item) = own.or_else(|| {
        let thir = compiler.crate_data(function.krate())?.thir();
        Some((thir, thir.item(function)?))
    })?;
    let Item::Function(signature) = item else {
        return None;
    };
    if signature.name.as_str() != name {
        return None;
    }
    let mut writer = Writer::new();
    thir::visualize::write_signature(&mut writer, thir.types(), compiler.crates(), signature);
    let shown = writer.finish();
    (!shown.contains("<error>")).then_some(shown)
}
