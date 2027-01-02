//! What is at a place of a file: the innermost node of the typed bodies, and what it names.

use std::cmp::Reverse;
use std::collections::HashSet;

use ast::CrateId;
use collect::DefId;
use compiler::{Compiler, Crates};
use thir::{
    Body, Expression, ExpressionId, ExpressionKind, Item, Local, Statement, Thir, Type, TypeId,
};
use utils::span::{FileId, Span, SpanLine};

use crate::position;

/// The innermost node at `at` of `file`, whose text is `text`.
pub(crate) fn at(
    compiler: &Compiler,
    krate: CrateId,
    file: FileId,
    text: &str,
    at: SpanLine,
) -> Option<Found> {
    let thir = compiler.crate_data(krate)?.thir();
    let mut search = Search {
        file,
        at,
        text,
        crates: compiler.crates(),
        found: None,
    };
    for body in bodies(thir) {
        search.body(thir, body);
    }
    search.constants(thir);
    search.found
}

/// What a node names.
#[derive(Debug, Clone)]
pub(crate) enum Target {
    /// the local that is declared there
    Local(Span),
    /// a variable that a closure captured, which is declared around it
    Capture(String),
    Call(DefId),
    /// a constant, or the struct of a struct literal
    Definition(DefId),
    /// a field or a variant of a named type
    Member(DefId, String),
}

pub(crate) fn bodies(thir: &Thir) -> impl Iterator<Item = &Body> {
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

pub(crate) struct Found {
    pub(crate) span: Span,
    rank: Rank,
    /// `None` for what is there but has no type worth saying, which still hides what is around it
    pub(crate) r#type: Option<TypeId>,
    pub(crate) name: Option<String>,
    pub(crate) target: Option<Target>,
}

/// Looks for the innermost node at one place of one file.
struct Search<'a> {
    file: FileId,
    at: SpanLine,
    text: &'a str,
    crates: &'a Crates,
    found: Option<Found>,
}

impl Search<'_> {
    fn body(&mut self, thir: &Thir, body: &Body) {
        let made = self.made_by_the_compiler(body);
        for expression in body.expressions() {
            if !made.contains(&std::ptr::from_ref(expression)) {
                self.expression(thir, body, expression);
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
            let Some(definition) = self.crates.definition(def) else {
                continue;
            };
            if self.covers(definition.span()) && &**definition.name() == word.as_str() {
                let name = Some(format!("const {word}"));
                if let Some(kept) = self.keep(span, Rank::Named, Some(*r#type), name) {
                    kept.target = Some(Target::Definition(def));
                }
            }
        }
    }

    fn declaration(&mut self, local: &Local) {
        // a local the compiler made has a span that is not its name
        if self.covers(local.span) && self.is_written(local.span, local.name.as_str()) {
            let name = Some(written_as(local));
            if let Some(kept) = self.keep(local.span, Rank::Named, Some(local.r#type), name) {
                kept.target = Some(Target::Local(local.span));
            }
        }
    }

    fn expression(&mut self, thir: &Thir, body: &Body, expression: &Expression) {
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
                    let target = Target::Local(local.span);
                    self.offer_named(span, Rank::Named, r#type, written_as(local), target);
                }
            }
            ExpressionKind::Constant(def) => {
                let name = self
                    .crates
                    .definition(*def)
                    .filter(|definition| self.is_written(span, definition.name()))
                    .map(|definition| format!("const {}", &**definition.name()));
                if let Some(kept) = self.keep(span, Rank::Named, r#type, name) {
                    kept.target = Some(Target::Definition(*def));
                }
            }
            ExpressionKind::Field { target, name, .. } => {
                let owner = named(thir, body.expression(*target).r#type);
                let shown = Some(name.as_str().to_owned());
                if let Some(kept) = self.keep(span, Rank::Named, r#type, shown) {
                    kept.target =
                        owner.map(|owner| Target::Member(owner, name.as_str().to_owned()));
                }
            }
            // a captured variable is a field behind a reference, and is written as the variable
            ExpressionKind::Dereference(operand) => match &body.expression(*operand).kind {
                ExpressionKind::Field { name, .. } if self.is_written(span, name.as_str()) => {
                    let shown = name.as_str().to_owned();
                    let target = Target::Capture(shown.clone());
                    self.offer_named(span, Rank::Capture, r#type, shown, target);
                }
                _ => self.offer(span, Rank::Unnamed, r#type, None),
            },
            ExpressionKind::Call { function, .. } => {
                self.offer_target(span, r#type, Target::Call(*function));
            }
            ExpressionKind::Struct { r#struct, .. } => {
                self.offer_target(span, r#type, Target::Definition(*r#struct));
            }
            ExpressionKind::Variant { name, .. } => match named(thir, expression.r#type) {
                Some(owner) => {
                    let target = Target::Member(owner, name.as_str().to_owned());
                    self.offer_target(span, r#type, target);
                }
                None => self.offer(span, Rank::Unnamed, r#type, None),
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
            _ => self.offer(span, Rank::Unnamed, r#type, None),
        }
    }

    fn offer_target(&mut self, span: Span, r#type: Option<TypeId>, target: Target) {
        if let Some(kept) = self.keep(span, Rank::Unnamed, r#type, None) {
            kept.target = Some(target);
        }
    }

    fn offer_named(
        &mut self,
        span: Span,
        rank: Rank,
        r#type: Option<TypeId>,
        name: String,
        target: Target,
    ) {
        if let Some(kept) = self.keep(span, rank, r#type, Some(name)) {
            kept.target = Some(target);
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
                target: None,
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

/// The definition of the type of a value, also of one behind a reference.
fn named(thir: &Thir, r#type: TypeId) -> Option<DefId> {
    match thir.types().get(r#type) {
        Type::Named { def, .. } => Some(*def),
        Type::Reference { inner, .. } => named(thir, *inner),
        _ => None,
    }
}
