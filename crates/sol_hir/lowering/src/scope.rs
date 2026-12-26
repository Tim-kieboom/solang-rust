//! The locals, captures and jump targets of the bodies being lowered.

use std::collections::HashMap;

use ast::Mutable;
use hir::{BodyBuilder, BodyId, CaptureSource, LabelId, LocalId, Resolution};
use utils::span::Span;
use vocab::Ident;

use crate::{LowerFaultKind, function::Lowerer};

/// One body under construction: the function, or a closure inside it. Closures are lowered while their
/// enclosing body waits, so the bodies form a stack.
pub(crate) struct BodyState {
    pub(crate) builder: BodyBuilder,
    scopes: Vec<Scope>,
    pub(crate) captures: Vec<CaptureEntry>,
    pub(crate) targets: Vec<Target>,
    /// inside the `else` of a limited loop: how many `targets` are outside it
    pub(crate) limit_else: Option<usize>,
    /// the parameters of a closure that are patterns: each is a hidden parameter, taken apart at the top of the body
    pub(crate) destructures: Vec<(hir::PatternId, LocalId)>,
    /// the parameters of a closure that have a written type
    pub(crate) parameter_types: Vec<(LocalId, hir::Type)>,
}

/// What one block declares.
#[derive(Default)]
struct Scope {
    locals: HashMap<String, LocalId>,
    /// the functions declared in the block, visible in all of it
    functions: HashMap<String, BodyId>,
}

/// What a name means in the scopes of one body.
enum Found {
    Local(LocalId),
    Function(BodyId),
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
    /// a loop with a head, which gives no value
    HeadedLoop,
    Block,
}

impl BodyState {
    pub(crate) fn new(builder: BodyBuilder) -> Self {
        Self {
            builder,
            scopes: vec![Scope::default()],
            captures: Vec::new(),
            targets: Vec::new(),
            limit_else: None,
            destructures: Vec::new(),
            parameter_types: Vec::new(),
        }
    }

    fn find(&self, name: &str) -> Option<Found> {
        self.scopes.iter().rev().find_map(|scope| {
            let local = scope.locals.get(name).copied().map(Found::Local);
            local.or_else(|| scope.functions.get(name).copied().map(Found::Function))
        })
    }
}

impl Lowerer<'_, '_> {
    pub(crate) fn top(&mut self) -> &mut BodyState {
        self.stack.last_mut().expect("a body is being lowered")
    }

    pub(crate) fn enter_scope(&mut self) {
        self.top().scopes.push(Scope::default());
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
                .and_then(|scope| scope.locals.get(name.as_str()))
        {
            return *local;
        }
        let local = self.top().builder.local(name.clone(), mutable);
        self.bind(name.as_str(), local, name.span);
        local
    }

    /// Makes `name` mean `local` in the current scope.
    pub(crate) fn bind(&mut self, name: &str, local: LocalId, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.locals.insert(name.to_owned(), local).is_some()
            || scope.functions.contains_key(name);
        self.check_shadowing(repeated, name, span);
    }

    /// [`Lowerer::bind`] for a name that was checked where it is declared.
    pub(crate) fn rebind(&mut self, name: &str, local: LocalId) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        scope.locals.insert(name.to_owned(), local);
    }

    /// Makes `name` mean the nested function `id` in the current scope.
    pub(crate) fn bind_function(&mut self, name: &str, id: BodyId, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.functions.insert(name.to_owned(), id).is_some()
            || scope.locals.contains_key(name);
        // an item in a body hides more than a local does (GRAMMAR 4.5)
        let taken = repeated || self.cx.resolver.hides_any_item(&self.viewer, name, span);
        self.check_shadowing(taken, name, span);
    }

    /// A new name may not be that of its own scope (`repeated`) or hide an item (GRAMMAR 4.1).
    fn check_shadowing(&mut self, repeated: bool, name: &str, span: Span) {
        if name == "_" {
            return;
        }

        if repeated || self.cx.resolver.hides_item(&self.viewer, name, span) {
            // a parameter is bound again for every default that sees it
            self.cx
                .fault_once(LowerFaultKind::ShadowedName { name: name.into() }, span);
        }
    }

    /// A local that no name of the source refers to (the iterator of a `for`).
    pub(crate) fn declare_hidden(&mut self, name: &str, span: Span) -> LocalId {
        let ident = Ident {
            span,
            str: utils::collections::shared_str::SharedStr::new(name),
        };
        self.top().builder.local(ident, Mutable::Mut)
    }

    /// What the name means in the bodies being lowered: a local of this body, one of an enclosing body (a
    /// capture), or a nested function. A nested function cannot read the locals around it.
    pub(crate) fn variable(&mut self, name: &str, span: Span) -> Option<Resolution> {
        let depth = self.stack.len() - 1;
        self.variable_in(depth, name, span)
    }

    fn variable_in(&mut self, depth: usize, name: &str, span: Span) -> Option<Resolution> {
        match self.stack[depth].find(name) {
            Some(Found::Local(local)) => return Some(Resolution::Local(local)),
            Some(Found::Function(id)) => return Some(Resolution::Nested(id)),
            None if depth == 0 => return None,
            None if depth == self.barrier => return self.outer_function(depth, name, span),
            None => (),
        }

        let source = match self.variable_in(depth - 1, name, span)? {
            Resolution::Local(local) => CaptureSource::Local(local),
            Resolution::Capture(index) => CaptureSource::Capture(index),
            other => return Some(other),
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

    /// The name looked up outside the nested function that starts at `depth`: only functions are usable there.
    fn outer_function(&mut self, depth: usize, name: &str, span: Span) -> Option<Resolution> {
        let found = self.stack[..depth]
            .iter()
            .rev()
            .find_map(|state| state.find(name))?;
        match found {
            Found::Function(id) => Some(Resolution::Nested(id)),
            Found::Local(_) => {
                self.cx.fault_once(
                    LowerFaultKind::LocalFromOuterFunction { name: name.into() },
                    span,
                );
                Some(Resolution::Error)
            }
        }
    }
}
