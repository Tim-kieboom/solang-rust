//! The locals, captures and jump targets of the bodies being lowered.

use std::collections::{HashMap, HashSet};

use ast::Mutable;
use collect::DefId;
use faults::{Faultable, Fix};
use hir::{BodyBuilder, BodyId, CaptureSource, LabelId, LocalId, Resolution};
use utils::{collections::shared_str::SharedStr, similar::closest, span::Span};
use vocab::Ident;

use crate::{LowerFault, LowerFaultKind, function::Lowerer};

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
    /// the `const` locals whose value is written as zero
    zero_constants: Vec<LocalId>,
}

/// What one block declares.
#[derive(Default)]
struct Scope {
    locals: HashMap<SharedStr, LocalId>,
    /// the functions declared in the block, visible in all of it
    functions: HashMap<SharedStr, BodyId>,
    /// the types declared in the block, likewise
    types: HashMap<SharedStr, DefId>,
    /// the names the imports of the block bind; the resolver knows what they mean
    imports: HashSet<SharedStr>,
}

/// What an item in a body sees of the blocks around it (GRAMMAR 4.5), by name.
pub(crate) type Ambient = HashMap<SharedStr, AmbientEntry>;

/// What one name means around an item: a type and a value may share it.
#[derive(Clone, Copy, Default)]
pub(crate) struct AmbientEntry {
    r#type: Option<DefId>,
    function: Option<BodyId>,
    /// a local, which the item knows only to say that it cannot read it
    local: bool,
}

/// What a name means in the scopes of one body.
enum Found {
    Local(LocalId),
    Function(BodyId),
}

/// A variable of an enclosing body that this closure reads.
pub(crate) struct CaptureEntry {
    pub(crate) name: SharedStr,
    pub(crate) source: CaptureSource,
}

/// Something `break` or `continue` can leave: a loop, or a labelled block (`break 'name value`).
pub(crate) struct Target {
    pub(crate) name: Option<SharedStr>,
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
            zero_constants: Vec::new(),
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
        self.bind(&name.str, local, name.span);
        local
    }

    /// Marks the local `name`, declared last, as a `const`, and whether its value is written as zero.
    pub(crate) fn mark_constant(&mut self, name: &SharedStr, zero: bool) {
        let state = self.top();
        let local = state.scopes.last().and_then(|scope| scope.locals.get(name));
        let Some(local) = local.copied() else {
            return;
        };
        state.builder.set_constant(local);
        if zero {
            state.zero_constants.push(local);
        }
    }

    pub(crate) fn is_zero_constant(&mut self, local: LocalId) -> bool {
        self.top().zero_constants.contains(&local)
    }

    /// Makes `name` mean `local` in the current scope.
    pub(crate) fn bind(&mut self, name: &SharedStr, local: LocalId, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.locals.insert(name.clone(), local).is_some()
            || scope.imports.contains(name)
            || scope.functions.contains_key(name)
            || scope.types.contains_key(name);
        self.check_shadowing(repeated, name, span);
    }

    /// [`Lowerer::bind`] for a name that was checked where it is declared.
    pub(crate) fn rebind(&mut self, name: &SharedStr, local: LocalId) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        scope.locals.insert(name.clone(), local);
    }

    /// Makes `name` mean the nested function `id` in the current scope.
    pub(crate) fn bind_function(&mut self, name: &SharedStr, id: BodyId, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.functions.insert(name.clone(), id).is_some()
            || scope.imports.contains(name)
            || scope.locals.contains_key(name)
            || scope.types.contains_key(name);
        // an item in a body hides more than a local does (GRAMMAR 4.5)
        self.check_item_shadowing(repeated, name, span);
    }

    /// Makes `name` mean the type `def` of the current block.
    pub(crate) fn bind_type(&mut self, name: &SharedStr, def: DefId, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = scope.types.insert(name.clone(), def).is_some()
            || scope.imports.contains(name)
            || scope.locals.contains_key(name)
            || scope.functions.contains_key(name);
        self.check_item_shadowing(repeated, name, span);
    }

    /// Takes `name`, which an import of the current block binds.
    pub(crate) fn bind_import(&mut self, name: &SharedStr, span: Span) {
        let scope = self.top().scopes.last_mut().expect("a scope");
        let repeated = !scope.imports.insert(name.clone());
        self.check_item_shadowing(repeated, name, span);
    }

    /// The type declared in a body that `name` means here.
    pub(crate) fn body_type(&self, name: &str) -> Option<DefId> {
        let mut scopes = self
            .stack
            .iter()
            .rev()
            .flat_map(|state| state.scopes.iter().rev());
        // an import of a block hides what the blocks around it declare
        match scopes.find(|scope| scope.types.contains_key(name) || scope.imports.contains(name)) {
            Some(scope) => scope.types.get(name).copied(),
            None => self.ambient.get(name)?.r#type,
        }
    }

    /// Reports a path the resolver could not follow, with the name that was likely meant by one that is not
    /// there at all.
    pub(crate) fn unresolved(&mut self, fault: resolve::ResolveFault) {
        let meant = match &fault.kind {
            resolve::ResolveFaultKind::UnknownName { name } => self.similar_name(name),
            _ => None,
        };
        self.report_name(LowerFaultKind::Resolve(fault.kind), fault.span, meant);
    }

    /// `UnknownName` for `name`, with the one that was likely meant.
    pub(crate) fn unknown_name(&mut self, name: &str, span: Span) {
        let meant = self.similar_name(name);
        let kind = LowerFaultKind::UnknownName { name: name.into() };
        self.report_name(kind, span, meant);
    }

    fn report_name(&mut self, kind: LowerFaultKind, span: Span, meant: Option<String>) {
        let mut fault = LowerFault::new_error(kind, span);
        if let Some(meant) = meant {
            let message = format!("did you mean `{meant}`?");
            fault = fault.with_fix(Fix::suggested(span, meant, message));
        }
        self.cx.report(fault);
    }

    /// The name of the body, around it or of its package that is closest to `name`.
    fn similar_name(&self, name: &str) -> Option<String> {
        let scopes = self.stack.iter().flat_map(|state| state.scopes.iter());
        let declared = scopes.flat_map(|scope| {
            let locals = scope.locals.keys();
            locals
                .chain(scope.functions.keys())
                .chain(scope.types.keys())
        });
        let package: Vec<_> = [collect::Namespace::Value, collect::Namespace::Type]
            .into_iter()
            .flat_map(|it| self.cx.map.names_in(self.viewer.package, it))
            .collect();
        let names = declared
            .chain(self.ambient.keys())
            .chain(&package)
            .map(|name| &**name);
        closest(name, names).map(str::to_owned)
    }

    /// What an item written here sees.
    pub(crate) fn visible(&self) -> Ambient {
        let mut visible = self.ambient.clone();
        for scope in self.stack.iter().flat_map(|state| state.scopes.iter()) {
            for name in &scope.imports {
                visible.remove(name);
            }
            for name in scope.locals.keys() {
                visible.entry(name.clone()).or_default().local = true;
            }
            for (name, def) in &scope.types {
                visible.entry(name.clone()).or_default().r#type = Some(*def);
            }
            for (name, id) in &scope.functions {
                visible.entry(name.clone()).or_default().function = Some(*id);
            }
        }
        visible
    }

    /// The name looked up in the blocks around the item that is lowered.
    fn ambient_variable(&mut self, name: &SharedStr, span: Span) -> Option<Resolution> {
        let entry = *self.ambient.get(name)?;
        if let Some(id) = entry.function {
            return Some(Resolution::Nested(id));
        }
        if !entry.local {
            return None;
        }
        let kind = LowerFaultKind::LocalFromOuterFunction {
            name: (&**name).into(),
        };
        self.cx.fault_once(kind, span);
        Some(Resolution::Error)
    }

    /// A new name may not be that of its own scope (`repeated`) or hide an item (GRAMMAR 4.1).
    /// An item or import of a body hides more than a local does, but what an enclosing block declares or
    /// imports it may hide (GRAMMAR 4.5).
    fn check_item_shadowing(&mut self, repeated: bool, name: &SharedStr, span: Span) {
        if repeated || self.cx.resolver.hides_any_item(&self.viewer, name, span) {
            self.cx.fault_once(
                LowerFaultKind::ShadowedName {
                    name: (&**name).into(),
                },
                span,
            );
        }
    }

    fn check_shadowing(&mut self, repeated: bool, name: &SharedStr, span: Span) {
        if &**name == "_" {
            return;
        }

        if repeated || self.cx.resolver.hides_item(&self.viewer, name, span) {
            // a parameter is bound again for every default that sees it
            self.cx.fault_once(
                LowerFaultKind::ShadowedName {
                    name: (&**name).into(),
                },
                span,
            );
        }
    }

    /// A local that no name of the source refers to (the iterator of a `for`).
    pub(crate) fn declare_hidden(&mut self, name: &str, span: Span) -> LocalId {
        let ident = Ident {
            span,
            str: SharedStr::new(name),
        };
        self.top().builder.local(ident, Mutable::Mut)
    }

    /// What the name means in the bodies being lowered: a local of this body, one of an enclosing body (a
    /// capture), or a nested function. A nested function cannot read the locals around it.
    pub(crate) fn variable(&mut self, name: &SharedStr, span: Span) -> Option<Resolution> {
        let depth = self.stack.len() - 1;
        self.variable_in(depth, name, span)
    }

    /// `this` in the body that is lowered: the value of the method, which a closure captures.
    pub(crate) fn this_value(&mut self) -> Resolution {
        self.this_in(self.stack.len() - 1)
    }

    fn this_in(&mut self, depth: usize) -> Resolution {
        if depth == 0 || self.stack[depth].builder.kind() != hir::BodyKind::Closure {
            return Resolution::ThisValue;
        }
        let source = match self.this_in(depth - 1) {
            Resolution::Capture(index) => CaptureSource::Capture(index),
            _ => CaptureSource::This,
        };
        self.capture(depth, &SharedStr::new("this"), source)
    }

    /// The capture called `name` of the closure at `depth`, added when it is the first read.
    fn capture(&mut self, depth: usize, name: &SharedStr, source: CaptureSource) -> Resolution {
        let captures = &mut self.stack[depth].captures;
        let index = match captures.iter().position(|entry| entry.name == *name) {
            Some(index) => index,
            None => {
                captures.push(CaptureEntry {
                    name: name.clone(),
                    source,
                });
                captures.len() - 1
            }
        };
        Resolution::Capture(index as u32)
    }

    fn variable_in(&mut self, depth: usize, name: &SharedStr, span: Span) -> Option<Resolution> {
        match self.stack[depth].find(name) {
            Some(Found::Local(local)) => return Some(Resolution::Local(local)),
            Some(Found::Function(id)) => return Some(Resolution::Nested(id)),
            None if depth == 0 => return self.ambient_variable(name, span),
            None if depth == self.barrier => return self.outer_function(depth, name, span),
            None => (),
        }

        let source = match self.variable_in(depth - 1, name, span)? {
            Resolution::Local(local) => CaptureSource::Local(local),
            Resolution::Capture(index) => CaptureSource::Capture(index),
            other => return Some(other),
        };
        Some(self.capture(depth, name, source))
    }

    /// The name looked up outside the nested function that starts at `depth`: only functions are usable there.
    fn outer_function(&mut self, depth: usize, name: &SharedStr, span: Span) -> Option<Resolution> {
        let found = self.stack[..depth]
            .iter()
            .rev()
            .find_map(|state| state.find(name));
        let Some(found) = found else {
            return self.ambient_variable(name, span);
        };
        match found {
            Found::Function(id) => Some(Resolution::Nested(id)),
            Found::Local(_) => {
                self.cx.fault_once(
                    LowerFaultKind::LocalFromOuterFunction {
                        name: (&**name).into(),
                    },
                    span,
                );
                Some(Resolution::Error)
            }
        }
    }
}
