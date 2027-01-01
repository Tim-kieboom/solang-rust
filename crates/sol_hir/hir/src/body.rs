//! A [`Body`] holds the nodes of one body of code in arenas, and [`Hir`] holds the items and bodies of
//! one crate.

use std::collections::{HashMap, HashSet};

use ast::{CrateId, Mutable};
use collect::DefId;
use utils::{
    collections::{array::Arr, id_arena::IdArena},
    span::Span,
};
use vocab::Ident;

use crate::{
    BodyId, Expression, ExpressionId, ExpressionKind, Function, Item, ItemKind, LabelId, LocalId,
    Origin, Pattern, PatternId, PatternKind,
};

/// What the body is the body of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyKind {
    Function,
    Closure,
    /// the initializer of a constant or global
    Constant,
    /// a default argument or field default
    Default,
    /// an array length, an enum discriminant or a `limit` range
    Compile,
    /// a contract, invariant or law
    Contract,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    /// declared with `const`, so its value is known when it is compiled
    pub constant: bool,
    pub name: Ident,
    pub mutable: Mutable,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub name: Ident,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Body {
    id: BodyId,
    kind: BodyKind,
    span: Span,
    /// the locals that hold the arguments, in order
    parameters: Arr<LocalId>,
    value: ExpressionId,
    expressions: IdArena<ExpressionId, Expression>,
    patterns: IdArena<PatternId, Pattern>,
    locals: IdArena<LocalId, Local>,
    labels: IdArena<LabelId, Label>,
}

impl Body {
    pub fn id(&self) -> BodyId {
        self.id
    }

    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn parameters(&self) -> &[LocalId] {
        &self.parameters
    }

    /// The expression the body evaluates to.
    pub fn value(&self) -> ExpressionId {
        self.value
    }

    pub fn expression(&self, id: ExpressionId) -> &Expression {
        self.expressions.force_get(id)
    }

    pub fn pattern(&self, id: PatternId) -> &Pattern {
        self.patterns.force_get(id)
    }

    pub fn local(&self, id: LocalId) -> &Local {
        self.locals.force_get(id)
    }

    pub fn label(&self, id: LabelId) -> &Label {
        self.labels.force_get(id)
    }

    pub fn expressions(&self) -> impl Iterator<Item = (ExpressionId, &Expression)> {
        self.expressions.iter()
    }

    pub fn patterns(&self) -> impl Iterator<Item = (PatternId, &Pattern)> {
        self.patterns.iter()
    }

    pub fn locals(&self) -> impl Iterator<Item = (LocalId, &Local)> {
        self.locals.iter()
    }

    /// Whether any node is an error node: typeck skips a body that did not lower cleanly.
    pub fn has_errors(&self) -> bool {
        let expression = self
            .expressions()
            .any(|(_, node)| matches!(node.kind, ExpressionKind::Error));
        expression
            || self
                .patterns()
                .any(|(_, node)| matches!(node.kind, PatternKind::Error))
    }
}

/// Builds a [`Body`]: lowering allocates nodes while it walks the AST, then `finish` names the value.
#[derive(Debug)]
pub struct BodyBuilder {
    id: BodyId,
    kind: BodyKind,
    span: Span,
    parameters: Vec<LocalId>,
    expressions: IdArena<ExpressionId, Expression>,
    patterns: IdArena<PatternId, Pattern>,
    locals: IdArena<LocalId, Local>,
    labels: IdArena<LabelId, Label>,
}

impl BodyBuilder {
    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    pub fn new(id: BodyId, kind: BodyKind, span: Span) -> Self {
        Self {
            id,
            kind,
            span,
            parameters: Vec::new(),
            expressions: IdArena::new(),
            patterns: IdArena::new(),
            locals: IdArena::new(),
            labels: IdArena::new(),
        }
    }

    pub fn expression(&mut self, kind: ExpressionKind, span: Span) -> ExpressionId {
        self.expressions.alloc(Expression::new(kind, span))
    }

    /// A node that lowering made up for a piece of sugar.
    pub fn desugared(&mut self, kind: ExpressionKind, span: Span, origin: Origin) -> ExpressionId {
        self.expressions
            .alloc(Expression::desugared(kind, span, origin))
    }

    /// A node that was made before.
    pub fn node(&self, id: ExpressionId) -> &Expression {
        self.expressions.force_get(id)
    }

    /// The local that `expression` reads, when that is all it does.
    pub fn local_read(&self, expression: ExpressionId) -> Option<LocalId> {
        match &self.expressions.force_get(expression).kind {
            ExpressionKind::Path(path) if path.tail.is_empty() => match path.resolution {
                crate::Resolution::Local(local) => Some(local),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn set_constant(&mut self, local: LocalId) {
        self.locals.force_get_mut(local).constant = true;
    }

    pub fn pattern(&mut self, kind: PatternKind, span: Span) -> PatternId {
        self.patterns.alloc(Pattern::new(kind, span))
    }

    pub fn local(&mut self, name: Ident, mutable: Mutable) -> LocalId {
        let span = name.span;
        self.locals.alloc(Local {
            constant: false,
            name,
            mutable,
            span,
        })
    }

    /// A local that is a parameter: it is listed in `parameters` in the order of the calls.
    pub fn param(&mut self, name: Ident, mutable: Mutable) -> LocalId {
        let local = self.local(name, mutable);
        self.parameters.push(local);
        local
    }

    pub fn label(&mut self, name: Ident) -> LabelId {
        let span = name.span;
        self.labels.alloc(Label { name, span })
    }

    pub fn finish(self, value: ExpressionId) -> Body {
        Body {
            id: self.id,
            kind: self.kind,
            span: self.span,
            parameters: Arr::from_vec(self.parameters),
            value,
            expressions: self.expressions,
            patterns: self.patterns,
            locals: self.locals,
            labels: self.labels,
        }
    }
}

/// The items and bodies of one crate, by definition and by body id.
#[derive(Debug, Clone)]
pub struct Hir {
    krate: CrateId,
    items: HashMap<DefId, Item>,
    bodies: HashMap<BodyId, Body>,
    /// the items declared inside bodies
    local: HashSet<DefId>,
    /// the `#![..]` of its files
    inner: Vec<ast::Attribute>,
}

impl Hir {
    pub fn new(krate: CrateId) -> Self {
        Self {
            krate,
            items: HashMap::new(),
            bodies: HashMap::new(),
            local: HashSet::new(),
            inner: Vec::new(),
        }
    }

    pub fn krate(&self) -> CrateId {
        self.krate
    }

    pub fn insert_item(&mut self, item: Item) {
        self.items.insert(item.def, item);
    }

    /// Says that the item of `def` is declared inside a body.
    pub fn mark_local(&mut self, def: DefId) {
        self.local.insert(def);
    }

    pub fn is_local(&self, def: DefId) -> bool {
        def.is_nested() || self.local.contains(&def)
    }

    pub fn add_inner_attributes(&mut self, attributes: impl IntoIterator<Item = ast::Attribute>) {
        self.inner.extend(attributes);
    }

    pub fn inner_attributes(&self) -> &[ast::Attribute] {
        &self.inner
    }

    pub fn insert_body(&mut self, body: Body) {
        self.bodies.insert(body.id(), body);
    }

    /// The function declared inside a body whose own body is `id`: the item [`DefId::nested`] names.
    pub fn nested(&self, id: BodyId) -> Option<&Function> {
        match &self.item(DefId::nested(id.owner(), id.index()))?.kind {
            ItemKind::Function(function) => Some(function),
            _ => None,
        }
    }

    pub fn item(&self, def: DefId) -> Option<&Item> {
        self.items.get(&def)
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.get(&id)
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn bodies(&self) -> impl Iterator<Item = &Body> {
        self.bodies.values()
    }
}
