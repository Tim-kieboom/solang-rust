//! One body, HIR to THIR, in source order. What is not built yet is one `NotYetSupported` fault and an
//! error node; an error goes with every type, so it causes no second fault.

mod array;
mod call;
mod cast;
mod chain;
mod closure;
mod deref;
mod function_value;
mod usage;
pub(crate) use closure::Captures;
mod coerce;
mod constant;
mod consumer;
mod copy;
mod exhaustive;
mod facts;
mod flow;
mod generator;
mod generics;
mod index;
mod iteration;
mod operator;
mod pattern;
mod place;
mod slices;
mod structure;
mod tuple;
mod variant;

pub(crate) use constant::ConstLocal;
use facts::Asker;

use ast::Safety;
use std::collections::{HashMap, HashSet};

use collect::DefId;
use faults::Faultable;
use thir::{ExpressionKind, Local, OperatorResolution, Statement, StructBase, Type, TypeId};
use utils::{
    collections::array::Arr,
    span::{FileId, Span},
};
use vocab::{InternalType, Literal, NumberValue, StringKind};

use crate::{
    Checker, TypeFault, TypeFaultKind,
    checks::{Number, Requirement},
    infer::{Class, Conflict, Inference, Variable},
};

/// What a body is checked against.
pub(crate) struct Context<'h> {
    /// [`Safety::Unsafe`] in the body of an `unsafe` function, which may call others without a block
    pub(crate) safety: Safety,
    /// the item the body belongs to, which decides what it may see
    pub(crate) def: DefId,
    /// what `This` means
    pub(crate) receiver: Option<TypeId>,
    pub(crate) this: Option<thir::This>,
    /// the lifetimes that the signature and the head around it name
    pub(crate) lifetimes: Vec<&'h str>,
    /// the types of the parameters, in order; `None` for one that the body of a closure decides
    pub(crate) parameters: Vec<Option<TypeId>>,
    /// what the body of a closure reads of the variables around it
    pub(crate) captures: Captures,
    /// the type the value of the body must have, and every `return`; `None` for a constant without a
    /// written type
    pub(crate) expected: Option<TypeId>,
}

/// A loop around the expression that is checked.
struct LoopScope {
    label: Option<hir::LabelId>,
    id: thir::LoopId,
    /// the type of its `break` values so far
    result: Option<Variable>,
    /// a `for` over items, which gives no value (GRAMMAR 5.5)
    items: bool,
}

/// A checked expression and its type.
type Typed = (thir::ExpressionId, Variable);

struct BodyChecker<'c, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    checker: &'c mut Checker<'a, F>,
    source: &'a hir::Body,
    body: thir::Body,
    inference: Inference,
    def: DefId,
    receiver: Option<TypeId>,
    this: Option<thir::This>,
    /// what a `return` gives, in a function or a closure
    returns: Option<Variable>,
    /// whether a `return` was typed, by which a closure says what it gives
    returned: bool,
    /// the lifetimes a type written in the body can name
    lifetimes: Vec<&'a str>,
    /// [`Safety::Unsafe`] where an `unsafe` function may be called
    safety: Safety,
    locals: HashMap<hir::LocalId, (thir::LocalId, Variable)>,
    /// the locals whose values are known when compiling
    constants: HashMap<hir::LocalId, ConstLocal>,
    /// whether the body is one of an expression whose value is asked for
    querying: bool,
    /// inside a `const for`: how many loops are around it
    unrolling: Option<usize>,
    /// the locals of the copies of a `const for` that have gone out of scope
    unrolled: Vec<(thir::LocalId, Variable)>,
    /// the variable of every node, to write its type once the body is checked
    expression_types: Vec<(thir::ExpressionId, Variable)>,
    pattern_types: Vec<(thir::PatternId, Variable)>,
    /// the locals that are read, so that a variant block binds its payload only when it uses it
    read_locals: HashSet<hir::LocalId>,
    /// the loops around the expression, the innermost last
    loops: Vec<LoopScope>,
    /// the `match`es, checked for missing arms once the types are known
    matches: Vec<thir::ExpressionId>,
    /// the made variants of generic enums, whose type arguments have to be decided by the end
    variants: Vec<(Variable, Span)>,
    /// the `.Variant(..)`s, made once the type that is expected of them is known
    dot_variants: Vec<variant::DotVariant<'a>>,
    generators: Vec<generator::Generator>,
    /// `Ok` and the like of a generic enum, made once its type arguments are known
    bare_variants: Vec<(
        thir::ExpressionId,
        Variable,
        crate::enums::VariantName,
        Span,
    )>,
    /// what each `[]` holds, which something has to say
    empty_arrays: Vec<(Variable, Span)>,
    numbers: Vec<(Variable, Number, Span)>,
    requirements: Vec<(Variable, Requirement, Span)>,
    /// the source and target of each cast, judged once the types of the body are known
    casts: Vec<(Variable, thir::TypeId, Span)>,
    /// the calls of generic functions, whose type arguments are known at the end
    calls: Vec<generics::GenericCall>,
    /// where the name of the callee is, by where the call starts
    /// how many parameters the callee asks of the closure that is typed
    closure_takes: Option<usize>,
    /// what is asked of the argument that is typed, when it may name a generic function
    wanted_value: Option<closure::Expected>,
    captures: Captures,
    /// the nodes that read a captured variable, and whether that variable may be changed
    captured_places: HashMap<thir::ExpressionId, ast::Mutable>,
    callee_names: HashMap<(FileId, usize, usize), Span>,
    /// the `a[i]`s that read so far, by the node of the element
    indexed: HashMap<thir::ExpressionId, index::Indexed>,
    /// the places that `deref` reached, which `derefMut` reaches instead where they are changed
    derefs: HashMap<thir::ExpressionId, deref::Dereffed>,
    /// the `Fn(..)` that the `impl` result of the function promises
    promised: Option<thir::Callable>,
    /// the expressions that give what the function returns, where that is an `impl`
    results: HashSet<hir::ExpressionId>,
    /// the dereferences of a `*T`, which is as mutable as what it is reached through
    owned: HashSet<thir::ExpressionId>,
}

impl<'a, F> Checker<'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// Checks a body. Gives the THIR and the type of its value.
    pub(crate) fn check_body(
        &mut self,
        source: &'a hir::Body,
        context: Context<'a>,
    ) -> (thir::Body, TypeId) {
        self.check_expression(source, source.value(), context, None)
    }

    /// Types `root`, a node of `source`, as a body. With `constants` it is one whose value is asked for,
    /// which knows those locals and no others.
    pub(crate) fn check_expression(
        &mut self,
        source: &'a hir::Body,
        root: hir::ExpressionId,
        context: Context<'a>,
        constants: Option<&HashMap<hir::LocalId, ConstLocal>>,
    ) -> (thir::Body, TypeId) {
        let inference = Inference::new(self.language.c_types.keys().copied());
        let mut inference = inference;
        // a closure that nothing asks a type of gives what its body and its `return`s agree on
        // what stands behind an `impl` result is for the body to decide
        let hiding = context.expected.filter(|&it| {
            matches!(self.thir.types().get(it), Type::Opaque { function, .. } if *function == context.def)
        });
        let returns = match context.expected {
            Some(_) if hiding.is_some() => Some(inference.unknown(Class::Any)),
            Some(expected) => Some(inference.known(expected)),
            None if context.captures.of_closure() => Some(inference.unknown(Class::Any)),
            None => None,
        };
        let mut checker = BodyChecker {
            checker: self,
            source,
            body: thir::Body::new(),
            inference,
            def: context.def,
            receiver: context.receiver,
            this: context.this,
            returns,
            returned: false,
            lifetimes: context.lifetimes,
            safety: context.safety,
            locals: HashMap::new(),
            querying: constants.is_some(),
            constants: constants.cloned().unwrap_or_default(),
            unrolling: None,
            unrolled: Vec::new(),
            expression_types: Vec::new(),
            pattern_types: Vec::new(),
            read_locals: HashSet::new(),
            loops: Vec::new(),
            matches: Vec::new(),
            variants: Vec::new(),
            dot_variants: Vec::new(),
            generators: Vec::new(),
            bare_variants: Vec::new(),
            empty_arrays: Vec::new(),
            numbers: Vec::new(),
            requirements: Vec::new(),
            casts: Vec::new(),
            calls: Vec::new(),
            closure_takes: None,
            wanted_value: None,
            captures: context.captures,
            captured_places: HashMap::new(),
            callee_names: HashMap::new(),
            indexed: HashMap::new(),
            derefs: HashMap::new(),
            promised: None,
            results: HashSet::new(),
            owned: HashSet::new(),
        };
        for (local, r#type) in source.parameters().iter().zip(context.parameters) {
            let variable = match r#type {
                Some(r#type) => checker.inference.known(r#type),
                None => checker.inference.unknown(Class::Any),
            };
            let declared = checker.declare(*local, variable);
            checker.body.add_parameter(declared);
        }

        if hiding.is_some() {
            checker.expect_result(root);
        }
        let (value, variable) = checker.expression(root);
        let value = match context.expected {
            Some(expected) => {
                let expected = match checker.returns.filter(|_| hiding.is_some()) {
                    Some(returns) => returns,
                    None => checker.inference.known(expected),
                };
                let span = source.expression(root).span;
                let asker = checker.result_asker();
                if let facts::Asker::Result(written) = asker {
                    checker.body.set_result_written(written);
                }
                checker.coerce_value(value, variable, expected, asker, span)
            }
            None => value,
        };
        let (value, variable) = match checker.returns {
            Some(returns) if context.expected.is_none() && checker.returned => {
                let span = source.expression(root).span;
                let value = checker.coerce_value(value, variable, returns, Asker::Nothing, span);
                (value, returns)
            }
            _ => (value, variable),
        };
        checker.body.set_value(value);
        if let (Some(declared), Some(returns)) = (hiding, checker.returns) {
            let span = source.expression(root).span;
            let hidden = checker.inference.decide(returns, &mut checker.checker.thir);
            let def = checker.def;
            checker.promised_callable(hidden, span);
            checker.checker.hide(def, declared, hidden, span);
        }
        checker.finish(variable)
    }
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The type `written` stands for here: in an instance of a template its type parameters are what the
    /// instance is for.
    fn lowered(&mut self, written: &hir::Type) -> TypeId {
        if let Some(r#type) = self.type_value(written) {
            return r#type;
        }
        let r#type = self.checker.lower_type(written, self.receiver);
        if self.checker.instance.is_empty() {
            return r#type;
        }
        let instance = self.checker.instance.clone();
        self.checker.substitute(r#type, &instance)
    }

    /// The type written in the body, which introduces no lifetime.
    fn written_type(&mut self, written: &hir::Type) -> TypeId {
        self.checker.undeclared_in_body(written, &self.lifetimes);
        self.lowered(written)
    }

    /// Records which of the types of the body are moved, and what dropping them takes. A `&mut` is lent again
    /// each time it is read, until borrows are checked, so no reference is one of them.
    fn note_moved(&mut self) {
        let Some(auto_clone) = self.checker.language.auto_clone else {
            return;
        };
        let expressions = self
            .expression_types
            .iter()
            .map(|(id, _)| self.body.expression(*id).r#type);
        let locals = self
            .locals
            .values()
            .map(|(id, _)| self.body.local(*id).r#type);
        let patterns = self
            .pattern_types
            .iter()
            .map(|(id, _)| self.body.pattern(*id).r#type);
        let types: HashSet<TypeId> = expressions.chain(locals).chain(patterns).collect();
        let (mut moved, mut dropped, mut owning) = (HashSet::new(), HashSet::new(), HashSet::new());
        for r#type in types {
            let reference = matches!(
                self.checker.thir.types().get(r#type),
                Type::Reference { .. } | Type::Error
            );
            if reference || self.checker.satisfies(r#type, auto_clone) {
                continue;
            }
            moved.insert(r#type);
            if self.checker.needs_drop(r#type) {
                dropped.insert(r#type);
            }
            if self.checker.has_drop(r#type) {
                owning.insert(r#type);
            }
        }
        self.body.set_moved(moved);
        self.body.set_drops(dropped, owning);
        self.note_moved_fields(auto_clone);
    }

    /// The fields a struct update takes from its value may be of types that nothing in the body has.
    fn note_moved_fields(&mut self, auto_clone: DefId) {
        let updates: Vec<_> = self
            .expression_types
            .iter()
            .filter_map(|(id, _)| {
                let expression = self.body.expression(*id);
                match expression.kind {
                    ExpressionKind::Struct {
                        r#struct,
                        base: Some(StructBase::Value(base)),
                        ..
                    } => Some((r#struct, expression.r#type, base)),
                    _ => None,
                }
            })
            .collect();
        for (r#struct, r#type, base) in updates {
            let arguments: Vec<_> = match self.checker.thir.types().get(r#type) {
                Type::Named { arguments, .. } => arguments.iter().copied().collect(),
                _ => continue,
            };
            let Some(declared) = self.checker.structure_of(r#struct) else {
                continue;
            };
            let declared: Vec<_> = declared.fields.iter().map(|field| field.r#type).collect();
            let mut moved = HashSet::new();
            for (index, field) in declared.into_iter().enumerate() {
                let field = self.checker.substitute(field, &arguments);
                if !self.checker.satisfies(field, auto_clone) {
                    moved.insert(index);
                }
            }
            self.body.set_moved_fields(base, moved);
        }
    }

    fn finish(mut self, value: Variable) -> (thir::Body, TypeId) {
        // first: they write nodes and decide types that the rest reads
        self.decide_by_type_defaults();
        self.finish_generators();
        self.finish_dot_variants();
        self.finish_empty_arrays();
        for (expression, variable) in &self.expression_types {
            let r#type = self.inference.finish(*variable, &mut self.checker.thir);
            self.body.set_expression_type(*expression, r#type);
        }
        for (local, variable) in self.locals.values().chain(&self.unrolled) {
            let r#type = self.inference.finish(*variable, &mut self.checker.thir);
            self.body.set_local_type(*local, r#type);
        }

        for (pattern, variable) in &self.pattern_types {
            let r#type = self.inference.finish(*variable, &mut self.checker.thir);
            self.body.set_pattern_type(*pattern, r#type);
        }
        self.note_moved();
        for call in std::mem::take(&mut self.calls) {
            self.finish_generics(call);
        }
        for (variable, span) in std::mem::take(&mut self.variants) {
            let r#type = self.inference.finish(variable, &mut self.checker.thir);
            if r#type == TypeId::ERROR && !self.inference.is_error(variable) {
                self.fault(TypeFaultKind::CannotInfer, span);
            }
        }
        for expression in std::mem::take(&mut self.matches) {
            self.check_exhaustive(expression);
        }

        for (variable, number, span) in std::mem::take(&mut self.numbers) {
            let r#type = self.inference.finish(variable, &mut self.checker.thir);
            let out_of_range = match self.checker.thir.types().get(r#type) {
                Type::Primitive(primitive) => (!number
                    .fits(self.checker.target.fixed_width(*primitive)))
                .then(|| primitive.as_str()),
                Type::Named { def, .. } => self
                    .checker
                    .language
                    .c_types
                    .get(def)
                    .filter(|c_type| !number.within(c_type.literal_range()))
                    .map(|c_type| c_type.name()),
                _ => None,
            };
            if let Some(name) = out_of_range {
                let r#type = name.into();
                self.fault(TypeFaultKind::LiteralOutOfRange { r#type }, span);
            }
        }
        for (variable, requirement, span) in std::mem::take(&mut self.requirements) {
            let r#type = self.inference.finish(variable, &mut self.checker.thir);
            let found = self.checker.thir.types().get(r#type);
            // there is no value for the operator to work on
            if *found == Type::Primitive(InternalType::Never) {
                continue;
            }
            // a limited type is compared, and nothing else
            if matches!(found, Type::Limited { .. }) {
                if !matches!(requirement, Requirement::Equatable | Requirement::Ordered) {
                    self.fault(TypeFaultKind::LimitOperator, span);
                }
                continue;
            }
            let c_type = matches!(found, Type::Named { def, .. } if self.checker.language.c_types.contains_key(def));
            if !requirement.holds(found, c_type) {
                self.unsupported("this operator on these types", span);
            }
        }

        for (from, to, span) in std::mem::take(&mut self.casts) {
            self.check_cast(from, to, span);
        }

        let r#type = self.inference.finish(value, &mut self.checker.thir);
        (self.body, r#type)
    }

    fn check_exhaustive(&mut self, expression: thir::ExpressionId) {
        // how many fields each variant has, of the enums that the patterns test
        let tested: Vec<_> = self
            .pattern_types
            .iter()
            .map(|(pattern, _)| self.body.pattern(*pattern).r#type)
            .collect();
        let mut enums = HashMap::new();
        for r#type in tested {
            if let Type::Named { def, .. } = self.checker.thir.types().get(r#type) {
                let def = *def;
                if let Some(enumeration) = self.checker.enum_of(def) {
                    let fields: Vec<_> = enumeration
                        .variants
                        .iter()
                        .map(|variant| variant.fields.len())
                        .collect();
                    enums.insert(def, fields);
                }
            }
        }

        let expression = self.body.expression(expression);
        let ExpressionKind::Match { scrutinee, arms } = &expression.kind else {
            return;
        };
        // the `match` and what it looks at, not the arms
        let head = Span {
            end: self.body.expression(*scrutinee).span.end,
            ..expression.span
        };
        let scrutinee = self.body.expression(*scrutinee).r#type;
        let values = exhaustive::Values {
            target: self.checker.target,
            body: &self.body,
            types: self.checker.thir.types(),
            enums: &enums,
        };
        if values.cover(scrutinee, arms) == Some(false) {
            let r#type = self.type_name(scrutinee).into();
            self.fault(TypeFaultKind::NonExhaustiveMatch { r#type }, head);
        }
    }

    fn fault(&mut self, kind: TypeFaultKind, span: Span) {
        self.checker.faults.push(TypeFault::new_error(kind, span));
    }

    fn unsupported(&mut self, what: &str, span: Span) {
        self.fault(TypeFaultKind::NotYetSupported { what: what.into() }, span);
    }

    /// A node of the THIR whose type is `variable`.
    fn node(&mut self, kind: ExpressionKind, span: Span, variable: Variable) -> Typed {
        let expression = self.body.alloc_expression(thir::Expression {
            kind,
            // written again once the body is checked
            r#type: self.inference.known_type(variable).unwrap_or(TypeId::ERROR),
            span,
        });
        self.expression_types.push((expression, variable));
        (expression, variable)
    }

    fn typed(&mut self, kind: ExpressionKind, span: Span, r#type: TypeId) -> Typed {
        let variable = self.inference.known(r#type);
        self.node(kind, span, variable)
    }

    fn primitive(&mut self, primitive: InternalType) -> TypeId {
        self.checker.thir.intern(Type::Primitive(primitive))
    }

    /// The node of something that cannot be typed, after its fault.
    fn error_node(&mut self, span: Span) -> Typed {
        self.typed(ExpressionKind::Error, span, TypeId::ERROR)
    }

    fn not_yet(&mut self, what: &str, span: Span) -> Typed {
        self.unsupported(what, span);
        self.error_node(span)
    }

    fn declare(&mut self, source: hir::LocalId, variable: Variable) -> thir::LocalId {
        let local = self.source.local(source);
        let declared = self.body.alloc_local(Local {
            name: local.name.clone(),
            mutable: local.mutable,
            r#type: TypeId::ERROR,
            span: local.span,
            constant: local.constant,
        });
        self.locals.insert(source, (declared, variable));
        declared
    }

    /// A value of type `value` is used where `expected` is wanted.
    /// Gives whether it can be; a fault is reported when not.
    fn coerce(&mut self, value: Variable, expected: Variable, asker: Asker, span: Span) -> bool {
        // a value that is never there goes where any type is wanted
        if self.is_never(value) {
            return true;
        }
        match self
            .inference
            .unify(value, expected, self.checker.thir.types())
        {
            Ok(()) => return true,
            Err(Conflict::FloatToInt) => self.fault(TypeFaultKind::FloatToInt, span),
            // an integer literal is no float: `1.0` is
            Err(Conflict::IntegerAsFloat | Conflict::Mismatch) => {
                self.mismatched(value, expected, asker, span)
            }
        }
        false
    }

    /// Both operands of an operator have one type: that one, or the error type. A side that never ends goes
    /// with the type of the other.
    fn same_operands(&mut self, left: Variable, right: Variable, span: Span) -> Variable {
        if self.is_never(left) {
            return right;
        }
        if self.is_never(right) {
            return left;
        }
        let failed = self.inference.is_error(left) || self.inference.is_error(right);
        match self.inference.unify(left, right, self.checker.thir.types()) {
            Ok(()) if !failed => return left,
            Ok(()) => (),
            Err(Conflict::FloatToInt) => self.fault(TypeFaultKind::FloatToInt, span),
            Err(Conflict::Mismatch | Conflict::IntegerAsFloat) => {
                let left = self.describe(left).into();
                let right = self.describe(right).into();
                self.fault(TypeFaultKind::MismatchedOperands { left, right }, span)
            }
        }
        self.inference.known(TypeId::ERROR)
    }

    /// An operand may be a reference to the value the operator works on (O47): it is read through it. One
    /// reference, not a reference to a reference.
    fn operand(&mut self, (value, variable): Typed) -> Typed {
        let types = self.checker.thir.types();
        let Some((_, inner)) = self.inference.reference(variable, types) else {
            return (value, variable);
        };
        let span = self.body.expression(value).span;
        self.node(ExpressionKind::Dereference(value), span, inner)
    }

    fn expression(&mut self, id: hir::ExpressionId) -> Typed {
        use hir::ExpressionKind as Source;

        let source = self.source;
        let expression = source.expression(id);
        let span = expression.span;
        if let Some(scrutinee) = tried(expression) {
            return self.r#try(scrutinee, span);
        }
        if let Some(value) = copied(expression) {
            return self.copy(value, span);
        }
        if let Some(what) = unsupported_sugar(expression) {
            return self.not_yet(what, span);
        }
        match &expression.kind {
            Source::Unit => {
                let none = self.primitive(InternalType::None);
                self.typed(ExpressionKind::Unit, span, none)
            }
            Source::Discard => {
                let variable = self.inference.unknown(Class::Any);
                self.node(ExpressionKind::Discard, span, variable)
            }
            Source::Literal(literal) => self.literal(literal, span),
            Source::Path(path) => self.path(path, span),
            Source::CastFunction(written) => self.cast_value(written, span),
            Source::Unary { operator, operand } => self.unary(*operator, *operand, span),
            Source::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, *left, *right, span),
            Source::Assign { left, right } => self.assign(*left, *right, span),
            Source::AssignOperator {
                operator,
                left,
                right,
            } => self.assign_operator(*operator, *left, *right, span),
            Source::Block(block) => {
                let typed = self.block(block, span);
                if limited(expression) {
                    self.note_limit(typed.0);
                }
                typed
            }
            Source::Error => self.error_node(span),
            Source::Call { callee, arguments } => {
                if self.is_kept_panic(*callee) {
                    self.make_panic(id);
                }
                match self.reflected_get(*callee, arguments, span) {
                    Some(read) => read,
                    None => self.call(*callee, arguments, span),
                }
            }
            Source::CallValue { callee, arguments } => self.value_call(*callee, arguments, span),
            Source::Const(inner) => self.comptime(*inner, span),
            Source::TypeInfo(_) => self.runtime_type_info(span),
            Source::ConstForEach { local, list, body } => {
                self.const_for_each(*local, *list, *body, span)
            }
            Source::ConstFor {
                local,
                start,
                end,
                kind,
                body,
            } => self.const_for(*local, (*start, *end), *kind, *body, span),
            Source::MethodCall {
                receiver,
                name,
                generics,
                arguments,
            } => match self.reflected(*receiver) {
                Some(on) => self.reflect_method(on, name, arguments, id, span),
                None => self.method_call(*receiver, name, generics, arguments, span),
            },
            Source::Field { target, name } => match self.reflected(*target) {
                Some(on) => self.reflect_field(on, name, span),
                None => self.field(*target, name, span),
            },
            Source::Index { target, index } => self.index(*target, *index, span),
            Source::If {
                condition,
                then,
                otherwise,
            } => self.r#if(*condition, *then, *otherwise, span),
            Source::Loop {
                label,
                body,
                otherwise,
            } => {
                let items = matches!(
                    expression.origin,
                    hir::Origin::Desugar {
                        kind: hir::DesugarKind::ForLoop,
                        ..
                    }
                );
                self.r#loop(*label, *body, *otherwise, items, span)
            }
            Source::Overrun(value) => self.overrun(*value, span),
            Source::Match { scrutinee, arms } => self.r#match(*scrutinee, arms, span),
            Source::Break { label, value } => self.r#break(*label, *value, span),
            Source::Continue { label } => self.r#continue(*label, span),
            Source::Return(value) => self.r#return(*value, span),
            Source::AddressOf { mutable, operand } => self.address_of(*mutable, *operand, span),
            Source::Dereference(operand) => self.dereference(*operand, span),
            Source::Range { start, end, kind } => self.range(*start, *end, *kind, span),
            Source::Is {
                value,
                pattern,
                kind,
            } => self.is(*value, *pattern, *kind, span),
            Source::InferredVariant { name, arguments } => {
                self.dot_variant(name, arguments.as_deref().unwrap_or_default(), span)
            }
            Source::VariantAccess {
                mode: ast::VariantMode::Map,
                ..
            } => self.variant_map(id, span),
            Source::VariantAccess { .. } | Source::VariantElse { .. } => {
                self.variant_chain(id, span)
            }
            Source::Cast {
                r#type,
                value: Some(value),
            } => self.cast(r#type, *value, span),
            Source::Cast {
                r#type,
                value: None,
            } => self.default_value(r#type, span),
            Source::Array(items) => self.array_literal(items, span),
            Source::ArrayCast { r#type, items } => self.array_cast(r#type, items, span),
            Source::FromGenerator { r#type, generator } => {
                self.generator_cast(r#type, *generator, span)
            }
            Source::Generator { source, item } => self.generator(*source, *item, span),
            Source::Closure(closure) => {
                let expected = self
                    .results
                    .contains(&id)
                    .then_some(self.promised.as_ref())
                    .flatten()
                    .map(|promised| closure::Expected {
                        parameters: promised.parameters.to_vec(),
                        result: Some(promised.result),
                    });
                self.closure(closure, expected, span)
            }
            Source::Tuple(items) => self.tuple(items, span),
            Source::NamedTuple(_) => self.not_yet("a named tuple", span),
            Source::Await(_) | Source::Task { .. } | Source::Spawn { .. } => {
                self.not_yet("`async`", span)
            }
            // the block is all there is to it: what follows only asks what may be called
            Source::Unsafe(block) => {
                let outside = std::mem::replace(&mut self.safety, Safety::Unsafe);
                let typed = self.expression(*block);
                self.safety = outside;
                typed
            }
            Source::SolBlock(_) => self.not_yet("a `sol` block", span),
        }
    }

    fn literal(&mut self, literal: &Literal, span: Span) -> Typed {
        let Some((variable, number)) = self.literal_type(literal, span) else {
            return self.error_node(span);
        };
        if let Some(number) = number {
            self.numbers.push((variable, number, span));
        }
        self.node(ExpressionKind::Literal(literal.clone()), span, variable)
    }

    /// The type of a literal and, for a number, its value to check against the type; `None` after a fault.
    fn literal_type(
        &mut self,
        literal: &Literal,
        span: Span,
    ) -> Option<(Variable, Option<Number>)> {
        let (variable, number) = match literal {
            Literal::Int(value) => (
                self.inference.unknown(Class::Integer),
                Some(Number::Signed((*value).into())),
            ),
            Literal::Uint(value) => (
                self.inference.unknown(Class::Integer),
                Some(Number::Unsigned(*value)),
            ),
            Literal::Float(value) => (
                self.inference.unknown(Class::Float),
                Some(Number::Float(*value)),
            ),
            Literal::Suffixed(suffixed) => {
                let r#type = self.primitive(suffixed.suffix);
                let number = match suffixed.value {
                    NumberValue::Uint(value) => Number::Unsigned(value),
                    NumberValue::Int(value) => Number::Signed(value),
                    NumberValue::Float(value) => Number::Float(value),
                };
                (self.inference.known(r#type), Some(number))
            }
            Literal::Char(_) => {
                let r#type = self.primitive(InternalType::Char);
                (self.inference.known(r#type), None)
            }
            Literal::Bool(_) => {
                let r#type = self.primitive(InternalType::Bool);
                (self.inference.known(r#type), None)
            }
            Literal::String(string) if string.kind == StringKind::Plain => {
                let Some(str) = self.checker.language.str else {
                    self.fault(TypeFaultKind::MissingLangItem { item: "str" }, span);
                    return None;
                };
                let inner = self.checker.thir.intern(Type::named(str));
                let r#type = self.checker.thir.intern(Type::Reference {
                    mutable: ast::Mutable::Immut,
                    inner,
                });
                (self.inference.known(r#type), None)
            }
            Literal::String(_) => {
                self.unsupported("an f-string", span);
                return None;
            }
            Literal::Bytes(_) => {
                let element = self.primitive(InternalType::U8);
                let inner = self.checker.thir.intern(Type::Array {
                    kind: ast::ArrayKind::Unsized,
                    element,
                });
                let r#type = self.checker.thir.intern(Type::Reference {
                    mutable: ast::Mutable::Immut,
                    inner,
                });
                (self.inference.known(r#type), None)
            }
        };
        Some((variable, number))
    }

    fn path(&mut self, path: &hir::Path, span: Span) -> Typed {
        if path.resolution == hir::Resolution::Error {
            return self.error_node(span);
        }
        if let hir::Resolution::Definition(def) = path.resolution
            && path.tail.is_empty()
            && path.generics.is_empty()
            && self.checker.is_global(def)
        {
            let r#type = self.checker.global_type(def);
            return self.typed(ExpressionKind::Constant(def), span, r#type);
        }
        // `S.N` of a method block, which is resolved to the constant itself
        if let hir::Resolution::Definition(def) = path.resolution
            && path.tail.is_empty()
            && self.checker.is_constant(def)
        {
            return self.function_call(def, None, &[], &[], span);
        }
        if let Some(variant) = self.checker.variant_named(path) {
            return self.variant(variant, &[], span);
        }
        if let [name] = &*path.tail
            && name.generics.is_empty()
            && path.generics.is_empty()
        {
            return self.constant(path, &name.name, span);
        }
        if !path.tail.is_empty() || !path.generics.is_empty() {
            return self.not_yet("this path", span);
        }
        if let hir::Resolution::Definition(def) = path.resolution
            && matches!(
                self.checker.item_of(def).map(|item| &item.kind),
                Some(hir::ItemKind::Function(_))
            )
        {
            return self.function_value(def, None, span);
        }
        match (path.resolution, &self.this) {
            (hir::Resolution::Local(local), _) => match self.locals.get(&local) {
                Some(&(declared, variable)) => {
                    self.read_locals.insert(local);
                    self.node(ExpressionKind::Local(declared), span, variable)
                }
                None if self.querying || self.is_reflected(local) => {
                    self.compile_time_local(local, span)
                }
                // declared by a pattern that was not typed, and reported there
                None => self.error_node(span),
            },
            (hir::Resolution::Capture(index), _) => self.capture_read(index, span),
            (hir::Resolution::Nested(body), _) => {
                let function = DefId::nested(body.owner(), body.index());
                self.function_value(function, None, span)
            }
            (hir::Resolution::ThisValue, Some(this)) => {
                let r#type = this.r#type;
                self.typed(ExpressionKind::This, span, r#type)
            }
            _ => self.not_yet("the use of an item", span),
        }
    }

    fn unary(
        &mut self,
        operator: ast::UnaryOperatorKind,
        operand: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let operand = self.expression(operand);
        let (operand, variable) = self.operand(operand);
        if operator == ast::UnaryOperatorKind::Not && self.overloaded(variable).is_some() {
            return self.overloaded_not(operand, variable, span);
        }
        let requirement = match operator {
            ast::UnaryOperatorKind::Negative => Requirement::Signed,
            ast::UnaryOperatorKind::Not => Requirement::BoolOrInteger,
        };
        self.requirements.push((variable, requirement, span));
        let kind = ExpressionKind::Unary {
            operator,
            operand,
            resolution: OperatorResolution::Builtin,
        };
        self.node(kind, span, variable)
    }

    fn binary(
        &mut self,
        operator: ast::BinaryOperatorKind,
        left: hir::ExpressionId,
        right: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let Some((requirement, is_comparison)) = built_in(operator) else {
            return self.not_yet("this operator", span);
        };
        let left = self.expression(left);
        let right = self.expression(right);
        let (left, left_variable) = self.operand(left);
        let (right, right_variable) = self.operand(right);
        let compares = matches!(requirement, Requirement::Equatable | Requirement::Ordered);
        if !compares && self.refuses_limited([left_variable, right_variable], span) {
            return self.error_node(span);
        }

        let operands = self.same_operands(left_variable, right_variable, span);
        let logical = matches!(
            operator,
            ast::BinaryOperatorKind::LogicalAnd | ast::BinaryOperatorKind::LogicalOr
        );
        if !logical && self.overloaded(operands).is_some() {
            return self.overloaded_binary(operator, (left, right), operands, span);
        }
        self.requirements.push((operands, requirement, span));
        let result = if is_comparison {
            let bool = self.primitive(InternalType::Bool);
            self.inference.known(bool)
        } else {
            operands
        };
        let kind = ExpressionKind::Binary {
            operator,
            left,
            right,
            resolution: OperatorResolution::Builtin,
        };
        self.node(kind, span, result)
    }

    fn assign(&mut self, left: hir::ExpressionId, right: hir::ExpressionId, span: Span) -> Typed {
        let (left, place) = self.expression(left);
        let (right, value) = self.expression(right);
        self.assignable(left, span);
        let asker = Asker::Place(self.local_of(left).map(|(_, declared)| declared));
        self.coerce(value, place, asker, self.body.expression(right).span);
        let none = self.primitive(InternalType::None);
        self.typed(ExpressionKind::Assign { left, right }, span, none)
    }

    fn assign_operator(
        &mut self,
        operator: ast::BinaryOperatorKind,
        left: hir::ExpressionId,
        right: hir::ExpressionId,
        span: Span,
    ) -> Typed {
        let Some((requirement, false)) = built_in(operator) else {
            return self.not_yet("this operator", span);
        };
        let (left, place) = self.expression(left);
        let right = self.expression(right);
        self.assignable(left, span);
        let (right, value) = self.operand(right);
        if self.refuses_limited([place, value], span) {
            return self.error_node(span);
        }
        let operands = self.same_operands(place, value, span);
        if self.overloaded(operands).is_some() {
            return self.overloaded_assign(operator, (left, right), operands, span);
        }
        self.requirements.push((operands, requirement, span));

        let none = self.primitive(InternalType::None);
        let kind = ExpressionKind::AssignOperator {
            operator,
            left,
            right,
            resolution: OperatorResolution::Builtin,
        };
        self.typed(kind, span, none)
    }

    /// Reports `LimitOperator` when an operand is of a limited type, which has no arithmetic.
    fn refuses_limited(&mut self, operands: [Variable; 2], span: Span) -> bool {
        let limited = operands.into_iter().any(|variable| {
            let known = self.inference.known_type(variable);
            known
                .is_some_and(|it| matches!(self.checker.thir.types().get(it), Type::Limited { .. }))
        });
        if limited {
            self.fault(TypeFaultKind::LimitOperator, span);
        }
        limited
    }

    /// A local read by an expression that is worked out when compiling.
    fn compile_time_local(&mut self, local: hir::LocalId, span: Span) -> Typed {
        match self.constants.get(&local).cloned() {
            Some(ConstLocal::Value(value, r#type)) => self.constant_value(&value, r#type, span),
            Some(ConstLocal::Written(value, written)) => {
                let typed = self.expression(value);
                if let Some(written) = written {
                    let r#type = self.lowered(&written);
                    let expected = self.inference.known(r#type);
                    self.coerce(typed.1, expected, Asker::Nothing, span);
                }
                typed
            }
            None => self.not_yet("a value that is not known when it is compiled", span),
        }
    }

    /// Remembers the limit of the loop `looped` when it is a constant of a package or of a type, whose value
    /// is worked out later: a limit of zero is a warning (GRAMMAR 5.5).
    fn note_limit(&mut self, looped: thir::ExpressionId) {
        let ExpressionKind::Block { statements, .. } = &self.body.expression(looped).kind else {
            return;
        };
        let Some(Statement::Let { initializer, .. }) = statements.last() else {
            return;
        };
        let rounds = self.body.expression(*initializer);
        let constant = match &rounds.kind {
            ExpressionKind::Constant(def) => *def,
            ExpressionKind::Call {
                function,
                arguments,
                ..
            } if arguments.is_empty() && self.checker.is_constant(*function) => *function,
            _ => return,
        };
        let span = rounds.span;
        self.checker.thir.insert_limit(constant, span);
    }

    fn block(&mut self, block: &hir::Block, span: Span) -> Typed {
        if block.label.is_some() {
            return self.not_yet("a labelled block", span);
        }
        let mut statements = Vec::new();
        for statement in &block.statements {
            self.statement(statement, &mut statements);
        }
        let diverges = statements.iter().any(|statement| self.diverges(statement));
        let (tail, variable) = match block.tail {
            Some(tail) => {
                let (tail, variable) = self.expression(tail);
                (Some(tail), variable)
            }
            None => {
                let primitive = if diverges {
                    InternalType::Never
                } else {
                    InternalType::None
                };
                let r#type = self.primitive(primitive);
                (None, self.inference.known(r#type))
            }
        };
        let kind = ExpressionKind::Block {
            statements: Arr::from_vec(statements),
            tail,
        };
        self.node(kind, span, variable)
    }

    /// Whether nothing after `statement` is reached.
    fn diverges(&mut self, statement: &Statement) -> bool {
        let expression = match statement {
            Statement::Let { initializer, .. } => *initializer,
            Statement::Expression(expression) => *expression,
        };
        let never = self.never();
        self.body.expression(expression).r#type == never
    }

    fn r#return(&mut self, value: Option<hir::ExpressionId>, span: Span) -> Typed {
        let Some(expected) = self.returns else {
            return self.not_yet("`return` outside a function", span);
        };
        self.returned = true;
        if let Some(value) = value.filter(|_| self.promised.is_some()) {
            self.note_result(value);
        }
        let value = value.map(|value| self.expression(value));
        let (value, variable, value_span) = match value {
            Some((value, variable)) => (Some(value), variable, self.body.expression(value).span),
            None => {
                let none = self.primitive(InternalType::None);
                (None, self.inference.known(none), span)
            }
        };
        let value = match value {
            Some(value) => {
                let asker = self.result_asker();
                Some(self.coerce_value(value, variable, expected, asker, value_span))
            }
            None => {
                let asker = self.result_asker();
                self.coerce(variable, expected, asker, value_span);
                None
            }
        };
        let never = self.primitive(InternalType::Never);
        self.typed(ExpressionKind::Return(value), span, never)
    }

    fn statement(&mut self, statement: &hir::Statement, into: &mut Vec<Statement>) {
        match &statement.kind {
            hir::StatementKind::Let {
                pattern,
                r#type,
                initializer,
            } => self.declaration(*pattern, r#type.as_ref(), *initializer, into),
            hir::StatementKind::Expression(expression) => {
                into.push(Statement::Expression(self.expression(*expression).0));
            }
            // it is an item of its own, typed like the others
            hir::StatementKind::Function(_) | hir::StatementKind::Item(_) => (),
        }
    }

    fn declaration(
        &mut self,
        pattern: hir::PatternId,
        written: Option<&hir::Type>,
        initializer: hir::ExpressionId,
        into: &mut Vec<Statement>,
    ) {
        let source = self.source;
        if let hir::PatternKind::Binding { local, .. } = source.pattern(pattern).kind
            && source.local(local).constant
        {
            // what reflection gives is no local of the body
            if let Some(reflected) = self.reflected(initializer) {
                self.constants
                    .insert(local, constant::of_reflected(reflected));
                return;
            }
            let constant = ConstLocal::Written(initializer, written.cloned());
            self.constants.insert(local, constant);
        }
        let (mut initializer, mut variable) = self.expression(initializer);
        if let Some(written) = written
            && written.kind != hir::TypeKind::Infer
        {
            let declared = self.written_type(written);
            let declared = self.inference.known(declared);
            let span = self.body.expression(initializer).span;
            let asker = Asker::Declared(written.span);
            initializer = self.coerce_value(initializer, variable, declared, asker, span);
            variable = declared;
        }
        // `x := s[a..b]`: a part of an array is only had behind a reference
        if self.is_unsized_array(variable) {
            let span = self.body.expression(initializer).span;
            self.fault(TypeFaultKind::UnsizedValue, span);
        }

        let pattern = self.source.pattern(pattern);
        let local = match pattern.kind {
            hir::PatternKind::Wild => None,
            hir::PatternKind::Binding {
                local, sub: None, ..
            } => Some(self.declare(local, variable)),
            hir::PatternKind::Tuple(ref patterns) => {
                let value = (initializer, variable);
                return self.take_apart_tuple(patterns, value, pattern.span, into);
            }
            _ => return self.unsupported("this pattern", pattern.span),
        };
        into.push(Statement::Let { local, initializer });
    }
}

/// Sugar that needs traits: one fault for the whole of what lowering made of it, not one per call inside.
/// Whether `expression` is what a limited loop is written out as.
fn limited(expression: &hir::Expression) -> bool {
    matches!(
        expression.origin,
        hir::Origin::Desugar {
            kind: hir::DesugarKind::LimitedLoop,
            ..
        }
    )
}

fn unsupported_sugar(expression: &hir::Expression) -> Option<&'static str> {
    use hir::{DesugarKind, ExpressionKind, Origin};

    let Origin::Desugar { kind, .. } = expression.origin else {
        return None;
    };
    match (kind, &expression.kind) {
        (DesugarKind::ForLoop, ExpressionKind::Block(block)) => unbuilt_loop(block),
        _ => None,
    }
}

/// What `.copy` is written after.
fn copied(expression: &hir::Expression) -> Option<hir::ExpressionId> {
    use hir::{DesugarKind, ExpressionKind, Origin};

    let Origin::Desugar {
        kind: DesugarKind::Copy,
        ..
    } = expression.origin
    else {
        return None;
    };
    match &expression.kind {
        ExpressionKind::Call { arguments, .. } => arguments.first().map(|argument| argument.value),
        ExpressionKind::MethodCall { receiver, .. } => Some(*receiver),
        _ => None,
    }
}

/// What the `match` that lowering made of `value?` matches on.
fn tried(expression: &hir::Expression) -> Option<hir::ExpressionId> {
    match (&expression.origin, &expression.kind) {
        (
            hir::Origin::Desugar {
                kind: hir::DesugarKind::Try,
                ..
            },
            hir::ExpressionKind::Match { scrutinee, .. },
        ) => Some(*scrutinee),
        _ => None,
    }
}

/// The types a binary operator is built in for and whether it compares, or `None` for one that is not built.
fn built_in(operator: ast::BinaryOperatorKind) -> Option<(Requirement, bool)> {
    use ast::BinaryOperatorKind::*;
    let built_in = match operator {
        Add | Sub | Mul | Div | Rem | Pow => (Requirement::Numeric, false),
        And | Or | Xor => (Requirement::BoolOrInteger, false),
        ShiftLeft | ShiftRight => (Requirement::Integer, false),
        Eq | NotEq => (Requirement::Equatable, true),
        Lesser | Greater | LesserEQ | GreaterEq => (Requirement::Ordered, true),
        LogicalAnd | LogicalOr => (Requirement::Bool, true),
        // `</`, the overflow operators, `implies` and ranges
        _ => return None,
    };
    Some(built_in)
}

/// Which of the loops over items that are not built yet `block`, what lowering made of a `for`, is.
fn unbuilt_loop(block: &hir::Block) -> Option<&'static str> {
    // the iterator, and with a limit the rounds that are left
    (block.statements.len() > 1).then_some("a limit on a loop over items")
}
