//! The type of what is at a place: a local, a binding of a pattern or an expression of a typed body.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::Path;

use ast::CrateId;
use collect::DefId;
use compiler::{Compiler, Crates};
use serde_json::{Value, json};
use thir::{Body, Expression, ExpressionId, ExpressionKind, Item, Local, Statement, Thir, TypeId};
use utils::span::{FileId, Span, SpanLine};
use utils::visualize::Writer;

use crate::position;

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
    let mut search = Search {
        file,
        at: position::to_span(text, line, character),
        text,
        crates: None,
        found: None,
    };
    search.crates = Some(compiler.crates());
    for body in bodies(thir) {
        search.body(body);
    }
    search.constants(thir);

    let found = search.found?;
    let word = position::word_at(text, search.at);
    // on the name of what a call calls, the whole signature says more than what the call gives
    let signature = found
        .function
        .zip(word)
        .and_then(|(function, (span, word))| {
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

fn bodies(thir: &Thir) -> impl Iterator<Item = &Body> {
    let items = thir.bodies().map(|(_, body)| body);
    let instances = thir.instances().iter().map(|instance| &instance.body);
    let defaults = thir.defaults().map(|(_, _, body)| body);
    items.chain(instances).chain(defaults)
}

/// The name of `local` as its declaration writes it.
fn written_as(local: &Local) -> String {
    let keyword = if local.constant {
        "const "
    } else if local.mutable.is_mut() {
        "mut "
    } else {
        ""
    };
    format!("{keyword}{}", local.name.as_str())
}

/// Which of the nodes with one span says the most, least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Unnamed,
    /// what is written: a local or a field
    Named,
    Capture,
    /// it could not be typed, so nothing around it is worth saying
    Silent,
}

struct Found {
    span: Span,
    rank: Rank,
    /// `None` for what is there but has no type worth saying, which still hides what is around it
    r#type: Option<TypeId>,
    name: Option<String>,
    /// what is called, for a call
    function: Option<DefId>,
}

/// Looks for the innermost node at one place of one file.
struct Search<'a> {
    file: FileId,
    at: SpanLine,
    text: &'a str,
    crates: Option<&'a Crates>,
    found: Option<Found>,
}

impl Search<'_> {
    fn body(&mut self, body: &Body) {
        let made = self.made_by_the_compiler(body);
        for expression in body.expressions() {
            if !made.contains(&std::ptr::from_ref(expression)) {
                self.expression(body, expression);
            }
        }
        for local in body.locals() {
            self.declaration(local);
        }
    }

    /// The nodes that are not what is written where they stand: those the compiler adds to build an f-string
    /// or the like, around a local of its own.
    fn made_by_the_compiler(&self, body: &Body) -> HashSet<*const Expression> {
        let own = |local: &Local| !self.is_written(local.span, local.name.as_str());
        let uses_own = |id: ExpressionId| match body.expression(id).kind {
            ExpressionKind::Local(local) => own(body.local(local)),
            _ => false,
        };
        let mut made = HashSet::new();
        for expression in body.expressions() {
            match &expression.kind {
                ExpressionKind::Local(local) if own(body.local(*local)) => {
                    made.insert(std::ptr::from_ref(expression));
                }
                ExpressionKind::Reference { operand, .. } if uses_own(*operand) => {
                    made.insert(std::ptr::from_ref(expression));
                }
                // what a local of the compiler starts as
                ExpressionKind::Block { statements, .. } => {
                    for statement in statements.iter() {
                        if let Statement::Let {
                            local: Some(local),
                            initializer,
                        } = *statement
                            && own(body.local(local))
                        {
                            made.insert(std::ptr::from_ref(body.expression(initializer)));
                        }
                    }
                }
                _ => {}
            }
        }
        made
    }

    /// The constants of the packages, on their name where they are declared.
    fn constants(&mut self, thir: &Thir) {
        let Some((span, word)) = position::word_at(self.text, self.at) else {
            return;
        };
        let span = Span {
            path: self.file,
            ..span
        };
        for (def, item) in thir.items() {
            let Item::Global(r#type) = item else {
                continue;
            };
            let Some(definition) = self.crates.and_then(|crates| crates.definition(def)) else {
                continue;
            };
            if self.covers(definition.span()) && &**definition.name() == word.as_str() {
                let name = Some(format!("const {word}"));
                self.offer(span, Rank::Named, Some(*r#type), name);
            }
        }
    }

    fn declaration(&mut self, local: &Local) {
        // a local the compiler made has a span that is not its name
        if self.covers(local.span) && self.is_written(local.span, local.name.as_str()) {
            let name = Some(written_as(local));
            self.offer(local.span, Rank::Named, Some(local.r#type), name);
        }
    }

    fn expression(&mut self, body: &Body, expression: &Expression) {
        let span = expression.span;
        if !self.covers(span) {
            return;
        }
        let r#type = Some(expression.r#type);
        match &expression.kind {
            ExpressionKind::Local(local) => {
                let local = body.local(*local);
                // one of a pattern or a closure that is not spelled here says nothing
                if self.is_written(span, local.name.as_str()) {
                    self.offer(span, Rank::Named, r#type, Some(written_as(local)));
                }
            }
            ExpressionKind::Constant(def) => {
                let definition = self.crates.and_then(|crates| crates.definition(*def));
                let name = definition
                    .filter(|definition| self.is_written(span, definition.name()))
                    .map(|definition| format!("const {}", &**definition.name()));
                self.offer(span, Rank::Named, r#type, name);
            }
            ExpressionKind::Field { name, .. } => {
                self.offer(span, Rank::Named, r#type, Some(name.as_str().to_owned()));
            }
            // a captured variable is a field behind a reference, and is written as the variable
            ExpressionKind::Dereference(operand) => match &body.expression(*operand).kind {
                ExpressionKind::Field { name, .. } if self.is_written(span, name.as_str()) => {
                    self.offer(span, Rank::Capture, r#type, Some(name.as_str().to_owned()));
                }
                _ => self.offer(span, Rank::Unnamed, r#type, None),
            },
            ExpressionKind::Error => self.offer(span, Rank::Silent, None, None),
            // what holds statements has a type, but the place is between them
            ExpressionKind::Block { .. }
            | ExpressionKind::If { .. }
            | ExpressionKind::Loop { .. }
            | ExpressionKind::Match { .. }
            | ExpressionKind::Return(_)
            | ExpressionKind::Assign { .. }
            | ExpressionKind::AssignOperator { .. } => self.offer(span, Rank::Unnamed, None, None),
            ExpressionKind::Call { function, .. } => {
                if let Some(kept) = self.keep(span, Rank::Unnamed, r#type, None) {
                    kept.function = Some(*function);
                }
            }
            _ => self.offer(span, Rank::Unnamed, r#type, None),
        }
    }

    /// Keeps the innermost node. The compiler wraps its own nodes around what is written, with the same span:
    /// of those the highest rank is kept, and of equal ones the first.
    fn offer(&mut self, span: Span, rank: Rank, r#type: Option<TypeId>, name: Option<String>) {
        self.keep(span, rank, r#type, name);
    }

    /// [`Search::offer`], which gives the node when it was the one kept.
    fn keep(
        &mut self,
        span: Span,
        rank: Rank,
        r#type: Option<TypeId>,
        name: Option<String>,
    ) -> Option<&mut Found> {
        let depth = |span: Span, rank: Rank| {
            (
                (span.start.line, span.start.offset),
                Reverse((span.end.line, span.end.offset)),
                rank,
            )
        };
        let deeper = |found: &Found| depth(span, rank) > depth(found.span, found.rank);
        if self.found.as_ref().is_none_or(deeper) {
            self.found = Some(Found {
                span,
                rank,
                r#type,
                name,
                function: None,
            });
            return self.found.as_mut();
        }
        None
    }

    fn covers(&self, span: Span) -> bool {
        let at = (self.at.line, self.at.offset);
        span.path == self.file
            && (span.start.line, span.start.offset) <= at
            && at < (span.end.line, span.end.offset)
    }

    fn is_written(&self, span: Span, name: &str) -> bool {
        position::written(self.text, span).is_some_and(|written| written == name)
    }
}
