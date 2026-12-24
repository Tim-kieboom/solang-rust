//! The locals, captures and jump targets of the bodies being lowered.

use std::collections::HashMap;

use ast::Mutable;
use hir::{BodyBuilder, CaptureSource, LabelId, LocalId, Resolution};
use vocab::Ident;

use crate::{LowerFaultKind, function::Lowerer};

/// One body under construction: the function, or a closure inside it. Closures are lowered while their
/// enclosing body waits, so the bodies form a stack.
pub(crate) struct BodyState {
    pub(crate) builder: BodyBuilder,
    scopes: Vec<HashMap<String, LocalId>>,
    pub(crate) captures: Vec<CaptureEntry>,
    pub(crate) targets: Vec<Target>,
    /// the parameters of a closure that are patterns: each is a hidden parameter, taken apart at the top of the body
    pub(crate) destructures: Vec<(hir::PatternId, LocalId)>,
}

/// A variable of an enclosing body that this closure reads.
pub(crate) struct CaptureEntry {
    pub(crate) name: String,
    pub(crate) source: CaptureSource,
}

/// Something `break` or `continue` can leave: a loop, or a labelled block (`break 'name value`).
pub(crate) struct Target {
    pub(crate) name: Option<String>,
    pub(crate) label: Option<LabelId>,
    pub(crate) kind: TargetKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetKind {
    Loop,
    Block,
}

impl BodyState {
    pub(crate) fn new(builder: BodyBuilder) -> Self {
        Self {
            builder,
            scopes: vec![HashMap::new()],
            captures: Vec::new(),
            targets: Vec::new(),
            destructures: Vec::new(),
        }
    }

    fn find_local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }
}

impl Lowerer<'_, '_> {
    pub(crate) fn top(&mut self) -> &mut BodyState {
        self.stack.last_mut().expect("a body is being lowered")
    }

    pub(crate) fn enter_scope(&mut self) {
        self.top().scopes.push(HashMap::new());
    }

    pub(crate) fn leave_scope(&mut self) {
        self.top().scopes.pop();
    }

    /// Runs `inner` in a scope of its own: what it declares is gone afterwards.
    pub(crate) fn scoped<T>(&mut self, inner: impl FnOnce(&mut Self) -> T) -> T {
        self.enter_scope();
        let value = inner(self);
        self.leave_scope();
        value
    }

    /// A new local in the current scope. A local may hide one of an enclosing block (O136), not one of its own
    /// scope.
    pub(crate) fn declare(&mut self, name: &Ident, mutable: Mutable) -> LocalId {
        if self.reuse_bindings
            && let Some(local) = self
                .top()
                .scopes
                .last()
                .and_then(|scope| scope.get(name.as_str()))
        {
            return *local;
        }
        let local = self.top().builder.local(name.clone(), mutable);
        self.bind(name.as_str(), local, name.span);
        local
    }

    /// Makes `name` mean `local` in the current scope.
    pub(crate) fn bind(&mut self, name: &str, local: LocalId, span: utils::span::Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.insert(name.to_owned(), local).is_some();
        if repeated && name != "_" {
            self.cx
                .fault(LowerFaultKind::ShadowedName { name: name.into() }, span);
        }
    }

    /// A local that no name of the source refers to (the iterator of a `for`).
    pub(crate) fn declare_hidden(&mut self, name: &str, span: utils::span::Span) -> LocalId {
        let ident = Ident {
            span,
            str: utils::collections::shared_str::SharedStr::new(name),
        };
        self.top().builder.local(ident, Mutable::Mut)
    }

    /// A variable the name means: a local of this body, or one of an enclosing body (a capture).
    pub(crate) fn variable(&mut self, name: &str) -> Option<Resolution> {
        let depth = self.stack.len() - 1;
        self.variable_in(depth, name)
    }

    fn variable_in(&mut self, depth: usize, name: &str) -> Option<Resolution> {
        if let Some(local) = self.stack[depth].find_local(name) {
            return Some(Resolution::Local(local));
        }
        if depth == 0 {
            return None;
        }

        let source = match self.variable_in(depth - 1, name)? {
            Resolution::Local(local) => CaptureSource::Local(local),
            Resolution::Capture(index) => CaptureSource::Capture(index),
            _ => return None,
        };
        let captures = &mut self.stack[depth].captures;
        let index = match captures.iter().position(|entry| entry.name == name) {
            Some(index) => index,
            None => {
                captures.push(CaptureEntry {
                    name: name.to_owned(),
                    source,
                });
                captures.len() - 1
            }
        };
        Some(Resolution::Capture(index as u32))
    }
}
