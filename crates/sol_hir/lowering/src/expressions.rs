use ast::{Asyncness, Capture, ExpressionKind as Syntax, ForKind, IfBranch};
use collect::DefKind;
use hir::{
    Argument, CaptureMode, ClosureKind, DesugarKind, ExpressionId, ExpressionKind, LanguageItem,
    LocalId, Origin, Path, Resolution,
};
use utils::collections::shared_str::SharedStr;
use utils::{collections::array::Arr, span::Span};
use vocab::{Ident, InternalType, Literal, NumberValue};

use crate::{
    LowerFaultKind,
    function::Lowerer,
    scope::{Target, TargetKind},
};

/// What a closure or a generator is, for [`Lowerer::closure_like`].
pub(crate) struct ClosureSpec<'s> {
    pub(crate) kind: ClosureKind,
    pub(crate) asyncness: Asyncness,
    pub(crate) capture: Capture,
    /// the names captured weakly (`Fn{weak w => ..}`)
    pub(crate) weak: &'s [Ident],
}

impl Lowerer<'_, '_> {
    pub(crate) fn emit(&mut self, kind: ExpressionKind, span: Span) -> ExpressionId {
        self.top().builder.expression(kind, span)
    }

    /// A node that belongs to a piece of sugar.
    pub(crate) fn emit_desugared(
        &mut self,
        kind: ExpressionKind,
        span: Span,
        sugar: DesugarKind,
    ) -> ExpressionId {
        self.top()
            .builder
            .desugared(kind, span, Origin::desugar(sugar, span))
    }

    fn error_expression(&mut self, span: Span) -> ExpressionId {
        self.emit(ExpressionKind::Error, span)
    }

    pub(crate) fn expression(&mut self, id: ast::ExpressionId) -> ExpressionId {
        let krate = self.cx.krate;
        let Ok(node) = krate.expressions().get(id) else {
            self.cx.fault(
                LowerFaultKind::Internal("an expression id that is not in the arena".into()),
                Span::new_error(),
            );
            return self.error_expression(Span::new_error());
        };
        let span = node.span;

        match &node.kind {
            Syntax::None => self.emit(ExpressionKind::Unit, span),
            Syntax::Literal(literal) => self.emit(ExpressionKind::Literal(literal.clone()), span),
            Syntax::Binding(pattern) => self.binding(pattern, span),
            Syntax::Body(body) => self.body_block(*body),
            Syntax::Unary { left, operator } => {
                let operand = self.expression(*left);
                self.emit(
                    ExpressionKind::Unary {
                        operator: operator.kind,
                        operand,
                    },
                    span,
                )
            }
            Syntax::Binary {
                left,
                operator,
                right,
            } => {
                let left = self.expression(*left);
                let right = self.expression(*right);
                self.emit(
                    ExpressionKind::Binary {
                        operator: operator.kind,
                        left,
                        right,
                    },
                    span,
                )
            }
            Syntax::Call {
                name,
                args,
                generics,
                callee,
            } => self.call(name, args, generics, *callee, span),
            Syntax::If(node) => self.lower_if(node, span),
            Syntax::For(node) => self.lower_for(node, span),
            Syntax::Match(node) => self.lower_match(node, span),
            Syntax::Break { label, value } => {
                if value.is_some() && self.leaves_headed_loop(label.as_ref()) {
                    self.cx.fault(LowerFaultKind::BreakValueWithHead, span);
                }
                let target = self.break_target(label.as_ref(), span, true);
                let value = value.map(|value| self.expression(value));
                self.emit(
                    ExpressionKind::Break {
                        label: target.flatten(),
                        value,
                    },
                    span,
                )
            }
            Syntax::Continue { label } => {
                if self.continues_past_limit(label.as_ref()) {
                    self.cx.warning(LowerFaultKind::ContinueInLimitElse, span);
                }
                let target = self.break_target(label.as_ref(), span, false);
                self.emit(
                    ExpressionKind::Continue {
                        label: target.flatten(),
                    },
                    span,
                )
            }
            Syntax::Labeled { label, body } => {
                let id = self.top().builder.label(label.name.clone());
                self.top().targets.push(Target {
                    name: Some(label.name.str.clone()),
                    label: Some(id),
                    kind: TargetKind::Block,
                });
                let block = self.scoped(|lowerer| lowerer.block_of(*body, Some(id)));
                self.top().targets.pop();
                block
            }
            Syntax::Const(inner) => self.lower_const(*inner, span),
            Syntax::Return(value) => {
                let value = value.map(|value| self.expression(value));
                self.emit(ExpressionKind::Return(value), span)
            }
            Syntax::Ref { left, mutable } => {
                let operand = self.expression(*left);
                self.emit(
                    ExpressionKind::AddressOf {
                        mutable: *mutable,
                        operand,
                    },
                    span,
                )
            }
            Syntax::Deref(operand) => {
                let operand = self.expression(*operand);
                self.emit(ExpressionKind::Dereference(operand), span)
            }
            Syntax::Range { start, end, kind } => {
                let start = start.map(|start| self.expression(start));
                let end = end.map(|end| self.expression(end));
                self.emit(
                    ExpressionKind::Range {
                        start,
                        end,
                        kind: *kind,
                    },
                    span,
                )
            }
            Syntax::Index { target, index } => {
                let target = self.expression(*target);
                let index = self.expression(*index);
                self.emit(ExpressionKind::Index { target, index }, span)
            }
            Syntax::Field { target, name } => self.field(id, *target, name, span),
            Syntax::Try(value) => self.lower_try(*value, span),
            Syntax::Variant { name, args } => {
                let arguments = args.as_ref().map(|args| self.arguments(args));
                self.emit(
                    ExpressionKind::InferredVariant {
                        name: name.clone(),
                        arguments,
                    },
                    span,
                )
            }
            Syntax::VariantAccess {
                value,
                name,
                binding,
                body,
                mode,
                continues,
            } => {
                let value = self.expression(*value);
                let (binding, body) = self.variant_block(binding.as_ref(), *body, span);
                let shorthand = self.shorthand(binding, body);
                self.emit(
                    ExpressionKind::VariantAccess {
                        value,
                        name: name.clone(),
                        binding,
                        body,
                        shorthand,
                        mode: *mode,
                        continues: *continues,
                    },
                    span,
                )
            }
            Syntax::Format(pieces) => self.format_string(pieces, span),
            Syntax::CallValue { callee, args } => {
                let callee = self.expression(*callee);
                let arguments = self.arguments(args);
                self.emit(ExpressionKind::CallValue { callee, arguments }, span)
            }
            Syntax::VariantElse {
                value,
                body,
                continues,
            } => {
                let value = self.expression(*value);
                let body = self.body_block(*body);
                let continues = *continues;
                let kind = ExpressionKind::VariantElse {
                    value,
                    body,
                    continues,
                };
                self.emit(kind, span)
            }
            Syntax::Is {
                value,
                pattern,
                kind,
            } => {
                let value = self.expression(*value);
                let pattern = self.match_pattern(pattern);
                self.emit(
                    ExpressionKind::Is {
                        value,
                        pattern,
                        kind: *kind,
                    },
                    span,
                )
            }
            Syntax::Copy(value) => {
                let value = self.expression(*value);
                self.call_language_item(
                    LanguageItem::CopyCopy,
                    vec![value],
                    span,
                    DesugarKind::Copy,
                )
            }
            Syntax::TypeInfo(path) => self.lower_type_info(*path, span),
            Syntax::CastFunction(ty) => {
                let r#type = self.lower_type(ty);
                self.emit(ExpressionKind::CastFunction(r#type), span)
            }
            Syntax::Cast { ty, value } => {
                let r#type = self.lower_type(ty);
                let value = value.map(|value| self.expression(value));
                self.emit(ExpressionKind::Cast { r#type, value }, span)
            }
            Syntax::Array(items) => {
                let items = self.expressions(items);
                self.emit(ExpressionKind::Array(items), span)
            }
            Syntax::ArrayCast { ty, items } => {
                let r#type = self.lower_type(ty);
                let items = self.expressions(items);
                self.emit(ExpressionKind::ArrayCast { r#type, items }, span)
            }
            Syntax::Generator(generator) => self.generator(generator, span),
            Syntax::GeneratorCast { ty, generator } => {
                let r#type = self.lower_type(ty);
                let generator = self.generator(generator, span);
                self.emit(ExpressionKind::FromGenerator { r#type, generator }, span)
            }
            Syntax::Closure {
                weak,
                params,
                body,
                asyncness,
                capture,
            } => {
                let spec = ClosureSpec {
                    kind: ClosureKind::Closure,
                    asyncness: *asyncness,
                    capture: *capture,
                    weak,
                };
                self.closure_like(spec, span, |lowerer| {
                    match params {
                        Some(params) => {
                            for param in params.iter() {
                                lowerer.closure_parameter(param, span);
                            }
                        }
                        None => lowerer.implicit_parameter(span),
                    }
                    lowerer.body_block(*body)
                })
            }
            Syntax::SolBlock(body) => {
                let body = self.body_block(*body);
                self.emit(ExpressionKind::SolBlock(body), span)
            }
            Syntax::Unsafe(body) => {
                let body = self.body_block(*body);
                self.emit(ExpressionKind::Unsafe(body), span)
            }
            Syntax::Await(value) => {
                let value = self.expression(*value);
                self.emit(ExpressionKind::Await(value), span)
            }
            Syntax::Task { kind, body } => {
                let body = self.body_block(*body);
                self.emit(ExpressionKind::Task { kind: *kind, body }, span)
            }
            Syntax::Spawn { kind, body } => {
                let body = self.body_block(*body);
                self.emit(ExpressionKind::Spawn { kind: *kind, body }, span)
            }
            Syntax::Tuple(items) => {
                let items = self.expressions(items);
                self.emit(ExpressionKind::Tuple(items), span)
            }
            Syntax::NamedTuple(fields) => {
                let fields = fields
                    .iter()
                    .map(|field| {
                        let value = match field.value {
                            Some(value) => self.expression(value),
                            None => self.read_name(&field.name),
                        };
                        hir::FieldValue {
                            name: field.name.clone(),
                            value,
                        }
                    })
                    .collect();
                self.emit(ExpressionKind::NamedTuple(Arr::from_vec(fields)), span)
            }
        }
    }

    pub(crate) fn expressions(&mut self, items: &[ast::ExpressionId]) -> Arr<ExpressionId> {
        Arr::from_vec(items.iter().map(|item| self.expression(*item)).collect())
    }

    fn arguments(&mut self, arguments: &[ast::Argument]) -> Arr<Argument> {
        Arr::from_vec(
            arguments
                .iter()
                .map(|argument| Argument {
                    name: argument.name.clone(),
                    value: self.expression(argument.value),
                })
                .collect(),
        )
    }

    /// `name` read as a variable or an item: `Binding`, and the shorthand `name:` of a tuple.
    fn read_name(&mut self, name: &Ident) -> ExpressionId {
        let span = name.span;
        let path = match self.variable_or_this(name) {
            Some(resolution) => Path::new(resolution, span),
            None => self.names_path(std::slice::from_ref(name), span),
        };
        self.emit(ExpressionKind::Path(path), span)
    }

    pub(crate) fn variable_or_this(&mut self, ident: &Ident) -> Option<Resolution> {
        if ident.as_str() == "this" && self.has_this {
            return Some(Resolution::ThisValue);
        }
        self.variable(&ident.str, ident.span)
    }

    fn binding(&mut self, pattern: &ast::VariablePattern, span: Span) -> ExpressionId {
        match pattern {
            ast::VariablePattern::Discard => self.emit(ExpressionKind::Discard, span),
            ast::VariablePattern::Variable(name) => self.read_name(name),
        }
    }

    /// The names of `a.b.c` when it is a chain of names that starts with something that is not a variable: a path.
    fn path_chain(&mut self, id: ast::ExpressionId) -> Option<Vec<Ident>> {
        let names = self.flatten(id)?;
        let first = names.first()?;
        if self.variable_or_this(first).is_some() {
            return None;
        }
        Some(names)
    }

    fn flatten(&self, id: ast::ExpressionId) -> Option<Vec<Ident>> {
        let node = self.cx.krate.expressions().get(id).ok()?;
        match &node.kind {
            Syntax::Binding(ast::VariablePattern::Variable(name)) => Some(vec![name.clone()]),
            Syntax::Field { target, name } => {
                let mut names = self.flatten(*target)?;
                names.push(name.clone());
                Some(names)
            }
            _ => None,
        }
    }

    fn field(
        &mut self,
        id: ast::ExpressionId,
        target: ast::ExpressionId,
        name: &Ident,
        span: Span,
    ) -> ExpressionId {
        if let Some(names) = self.path_chain(id) {
            let path = self.names_path(&names, span);
            if self.starts_with_constant(&path) {
                return self.parts_of_constant(path, &names, names.len(), span);
            }
            return self.emit(ExpressionKind::Path(path), span);
        }
        let target = self.expression(target);
        self.emit(
            ExpressionKind::Field {
                target,
                name: name.clone(),
            },
            span,
        )
    }

    fn call(
        &mut self,
        name: &Ident,
        args: &[ast::Argument],
        generics: &[ast::TypeNode],
        callee: Option<ast::ExpressionId>,
        span: Span,
    ) -> ExpressionId {
        let path_names = match callee {
            None => Some(vec![name.clone()]),
            Some(callee) => self.path_chain(callee).map(|mut names| {
                names.push(name.clone());
                names
            }),
        };

        if let Some(names) = path_names {
            let path = match self.is_reflected_get(&names, args) {
                true => Path::new(Resolution::Language(LanguageItem::Get), span),
                false => self.called_path(&names, span),
            };
            // `ORIGIN.doubled()` calls a method of the value of a constant
            if self.starts_with_constant(&path) {
                let receiver = self.parts_of_constant(path, &names, names.len() - 1, span);
                let generics = self.types(generics);
                let arguments = self.arguments(args);
                let kind = ExpressionKind::MethodCall {
                    receiver,
                    name: name.clone(),
                    generics,
                    arguments,
                };
                return self.emit(kind, span);
            }
            let callee = self.callee_path(path, &names, generics, span);
            let arguments = self.arguments(args);
            return self.emit(ExpressionKind::Call { callee, arguments }, span);
        }

        let receiver = self.expression(callee.expect("a callee when the path is not one"));
        let generics = self.types(generics);
        let arguments = self.arguments(args);
        self.emit(
            ExpressionKind::MethodCall {
                receiver,
                name: name.clone(),
                generics,
                arguments,
            },
            span,
        )
    }

    /// Whether `path` is a constant of a package and names after it.
    fn starts_with_constant(&self, path: &Path) -> bool {
        let Resolution::Definition(def) = path.resolution else {
            return false;
        };
        let definition = self
            .cx
            .map
            .definition(def)
            .or_else(|| self.cx.resolver.definition(def));
        !path.tail.is_empty()
            && definition.is_some_and(|definition| {
                matches!(definition.kind(), DefKind::Constant | DefKind::Global)
            })
    }

    /// The fields of a constant: `path` is the constant and `tail` of the `names`, of which the first `count`
    /// are read.
    fn parts_of_constant(
        &mut self,
        path: Path,
        names: &[Ident],
        count: usize,
        span: Span,
    ) -> ExpressionId {
        let head = names.len().saturating_sub(path.tail.len()).max(1);
        let to = |last: usize| {
            names
                .get(last)
                .map_or(span, |name| names[0].span.combine(name.span))
        };
        let constant = Path::new(path.resolution, to(head - 1));
        let mut value = self.emit(ExpressionKind::Path(constant), to(head - 1));
        for (position, name) in names.iter().enumerate().take(count).skip(head) {
            let kind = ExpressionKind::Field {
                target: value,
                name: name.clone(),
            };
            value = self.emit(kind, to(position));
        }
        value
    }

    /// The function a call names: a variable that holds a closure, or an item.
    /// What the names of a call are: a variable that holds a closure, or an item.
    /// Whether `names(args)` is `get(value, field)` of reflection: nothing else is called `get` here.
    fn is_reflected_get(&mut self, names: &[Ident], args: &[ast::Argument]) -> bool {
        matches!(names, [name] if name.as_str() == "get"
            && args.len() == 2
            && self.variable_or_this(name).is_none()
            && self.body_type("get").is_none()
            && self.lookup(&name.str, resolve::Slot::Value, name.span).is_none())
    }

    fn called_path(&mut self, names: &[Ident], call: Span) -> Path {
        let variable = match names {
            [only] => self.variable_or_this(only),
            _ => None,
        };
        match variable {
            Some(resolution) => Path::new(resolution, call),
            None => self.names_path(names, call),
        }
    }

    fn callee_path(
        &mut self,
        mut path: Path,
        names: &[Ident],
        generics: &[ast::TypeNode],
        span: Span,
    ) -> ExpressionId {
        path.generics = self.types(generics);
        // the callee is its names, not the call: a fault of what is called marks them
        let named = match names {
            [first, .., last] => first.span.combine(last.span),
            [only] => only.span,
            [] => span,
        };
        self.emit(ExpressionKind::Path(path), named)
    }

    /// `f(args)` where `f` is a prelude item the compiler names.
    pub(crate) fn call_language_item(
        &mut self,
        item: LanguageItem,
        arguments: Vec<ExpressionId>,
        span: Span,
        sugar: DesugarKind,
    ) -> ExpressionId {
        let callee = self.language_path(item, span, sugar);
        let arguments = arguments.into_iter().map(Argument::positional).collect();
        self.emit_desugared(
            ExpressionKind::Call {
                callee,
                arguments: Arr::from_vec(arguments),
            },
            span,
            sugar,
        )
    }

    pub(crate) fn language_path(
        &mut self,
        item: LanguageItem,
        span: Span,
        sugar: DesugarKind,
    ) -> ExpressionId {
        let path = Path::new(Resolution::Language(item), span);
        self.emit_desugared(ExpressionKind::Path(path), span, sugar)
    }

    fn lower_if(&mut self, node: &ast::If, span: Span) -> ExpressionId {
        // what the condition binds (`x is .Some(v)`) is visible in the `then` branch only
        let (condition, then) = self.scoped(|lowerer| {
            let condition = lowerer.expression(node.condition);
            let then = lowerer.body_block(node.then);
            (condition, then)
        });
        let otherwise = match &node.branch {
            None => None,
            Some(IfBranch::If(inner)) => Some(self.lower_if(inner, span)),
            Some(IfBranch::Else(body)) => Some(self.body_block(*body)),
        };
        self.emit(
            ExpressionKind::If {
                condition,
                then,
                otherwise,
            },
            span,
        )
    }

    fn lower_match(&mut self, node: &ast::Match, span: Span) -> ExpressionId {
        let scrutinee = self.expression(node.subject);
        let arms = node
            .arms
            .iter()
            .map(|arm| {
                self.scoped(|lowerer| {
                    let pattern = lowerer.match_pattern(&arm.pattern);
                    let guard = arm.guard.map(|guard| lowerer.expression(guard));
                    let body = lowerer.expression(arm.body);
                    hir::Arm {
                        pattern,
                        guard,
                        body,
                        span: arm.span,
                    }
                })
            })
            .collect();
        self.emit(
            ExpressionKind::Match {
                scrutinee,
                arms: Arr::from_vec(arms),
            },
            span,
        )
    }

    /// The `if`, `match`, `for` or block after a `const` (GRAMMAR 5.13).
    fn lower_const(&mut self, inner: ast::ExpressionId, span: Span) -> ExpressionId {
        let krate = self.cx.krate;
        if let Ok(node) = krate.expressions().get(inner)
            && let Syntax::For(looping) = &node.kind
        {
            return self.lower_const_for(looping, span);
        }
        let inner = self.expression(inner);
        self.emit(ExpressionKind::Const(inner), span)
    }

    /// `X.type`: `X` is a path, read as a type.
    fn lower_type_info(&mut self, path: ast::ExpressionId, span: Span) -> ExpressionId {
        let Some(names) = self.flatten(path) else {
            let what = "`.type` of this".into();
            self.cx.fault(LowerFaultKind::NotYetLowered { what }, span);
            return self.emit(ExpressionKind::Error, span);
        };
        let of = names
            .iter()
            .skip(1)
            .fold(names[0].span, |all, name| all.combine(name.span));
        let primitive = match &*names {
            [name] => name.as_str().parse::<InternalType>().ok(),
            _ => None,
        };
        let path = match primitive {
            Some(primitive) => Path::new(Resolution::Primitive(primitive), of),
            None => {
                let joined: Vec<_> = names.iter().map(|name| name.as_str()).collect();
                let joined = SharedStr::new(&joined.join("."));
                self.type_path(&joined, Arr::new(), of)
            }
        };
        let r#type = hir::Type {
            kind: hir::TypeKind::Path(path),
            span: of,
        };
        self.emit(ExpressionKind::TypeInfo(r#type), span)
    }

    /// `const for name in start..end` or over a list that reflection gives. What else is unrolled needs
    /// values that cannot be made yet.
    fn lower_const_for(&mut self, node: &ast::For, span: Span) -> ExpressionId {
        let krate = self.cx.krate;
        let head = match &node.kind {
            ForKind::Foreach {
                index: None,
                element,
                collection,
            } if node.label.is_none() && node.limit.is_none() => Some((element, *collection)),
            _ => None,
        };
        let name = head.and_then(|(element, _)| match &element.kind {
            ast::DeclareKind::Variable(name) => Some(Some(name)),
            ast::DeclareKind::Discard => Some(None),
            _ => None,
        });
        let (Some((_, collection)), Some(name)) = (head, name) else {
            let what = "a `const for` of this form".into();
            self.cx.fault(LowerFaultKind::NotYetLowered { what }, span);
            return self.emit(ExpressionKind::Error, span);
        };
        let range = match krate.expressions().get(collection).map(|it| &it.kind) {
            Ok(Syntax::Range {
                start: Some(start),
                end: Some(end),
                kind,
            }) => Some((*start, *end, *kind)),
            _ => None,
        };
        let over = match range {
            Some((start, end, kind)) => Ok((self.expression(start), self.expression(end), kind)),
            None => Err(self.expression(collection)),
        };
        let (local, body) = self.scoped(|lowerer| {
            let local = name.map(|name| lowerer.declare(name, ast::Mutable::Immut));
            (local, lowerer.body_block(node.body))
        });
        let kind = match over {
            Ok((start, end, kind)) => ExpressionKind::ConstFor {
                local,
                start,
                end,
                kind,
                body,
            },
            Err(list) => ExpressionKind::ConstForEach { local, list, body },
        };
        self.emit(kind, span)
    }

    /// Where `break` or `continue` goes. `Some(None)` is the innermost loop, `Some(Some(label))` a labelled one,
    /// `None` an unknown target (reported). A `break` may leave a labelled block, a `continue` only a loop.
    fn break_target(
        &mut self,
        label: Option<&ast::Lifetime>,
        span: Span,
        may_leave_block: bool,
    ) -> Option<Option<hir::LabelId>> {
        let state = self.top();
        let found = match label {
            Some(label) => state
                .targets
                .iter()
                .rev()
                .find(|target| {
                    target.name.as_deref() == Some(label.name.as_str())
                        && (may_leave_block || target.kind != TargetKind::Block)
                })
                .map(|target| target.label),
            None => state
                .targets
                .iter()
                .rev()
                .find(|target| target.kind != TargetKind::Block)
                .map(|_| None),
        };
        if found.is_none() {
            let kind = match label {
                Some(label) => LowerFaultKind::UnknownLabel {
                    name: label.name.as_str().into(),
                },
                None => LowerFaultKind::BreakOutsideLoop,
            };
            self.cx.fault(kind, span);
        }
        found
    }

    /// Whether a `continue` is in the `else` of a limited loop and goes to a loop around it.
    fn continues_past_limit(&mut self, label: Option<&ast::Lifetime>) -> bool {
        let state = self.top();
        let Some(outside) = state.limit_else else {
            return false;
        };
        let target = match label {
            Some(label) => state
                .targets
                .iter()
                .rposition(|target| target.name.as_deref() == Some(label.name.as_str())),
            None => state
                .targets
                .iter()
                .rposition(|target| target.kind != TargetKind::Block),
        };
        target.is_some_and(|target| target < outside)
    }

    /// Whether a `break` with this label, or none, leaves a loop that has a head.
    fn leaves_headed_loop(&mut self, label: Option<&ast::Lifetime>) -> bool {
        let mut targets = self.top().targets.iter().rev();
        let target = match label {
            Some(label) => {
                targets.find(|target| target.name.as_deref() == Some(label.name.as_str()))
            }
            None => targets.find(|target| target.kind != TargetKind::Block),
        };
        target.is_some_and(|target| target.kind == TargetKind::HeadedLoop)
    }

    fn variant_block(
        &mut self,
        binding: Option<&Ident>,
        body: ast::BodyId,
        span: Span,
    ) -> (hir::LocalId, ExpressionId) {
        self.scoped(|lowerer| {
            let name = binding.cloned().unwrap_or_else(|| Ident {
                span,
                str: utils::collections::shared_str::SharedStr::new("it"),
            });
            let local = lowerer.declare(&name, ast::Mutable::Immut);
            let body = lowerer.body_block(body);
            (local, body)
        })
    }

    /// `f"a{x}"`: `{ mut out := formatStart(); formatText(&mut out, "a"); formatDisplay(&mut out, &x); formatDone(out) }`
    fn format_string(&mut self, pieces: &[ast::FormatPiece], span: Span) -> ExpressionId {
        let sugar = DesugarKind::Format;
        let out = self.declare_hidden("out", span);
        let pattern = self.top().builder.pattern(
            hir::PatternKind::Binding {
                local: out,
                mutable: ast::Mutable::Mut,
                sub: None,
            },
            span,
        );
        let initializer = self.call_language_item(LanguageItem::FormatStart, vec![], span, sugar);
        let declared = hir::StatementKind::Let {
            pattern,
            r#type: None,
            initializer,
        };
        let mut statements = vec![hir::Statement::new(declared, span)];
        for piece in pieces {
            let (item, value, spec, at) = match piece {
                ast::FormatPiece::Text(text) => {
                    let text = vocab::LiteralString::new(text.clone());
                    let literal = ExpressionKind::Literal(Literal::String(text));
                    let value = self.emit_desugared(literal, span, sugar);
                    (LanguageItem::FormatText, value, Vec::new(), span)
                }
                ast::FormatPiece::Value { value, spec } => {
                    let value = self.expression(*value);
                    let at = self.top().builder.node(value).span;
                    // the value is only read
                    let borrowed = ExpressionKind::AddressOf {
                        mutable: ast::Mutable::Immut,
                        operand: value,
                    };
                    let borrowed = self.emit_desugared(borrowed, at, sugar);
                    let (item, spec) = self.hole_item(spec.as_deref(), at);
                    (item, borrowed, spec, at)
                }
            };
            let read = self.read_local(out, at, sugar);
            let into = ExpressionKind::AddressOf {
                mutable: ast::Mutable::Mut,
                operand: read,
            };
            let into = self.emit_desugared(into, at, sugar);
            let arguments = [into, value].into_iter().chain(spec).collect();
            let call = self.call_language_item(item, arguments, at, sugar);
            statements.push(hir::Statement::new(
                hir::StatementKind::Expression(call),
                at,
            ));
        }
        let built = self.read_local(out, span, sugar);
        let done = self.call_language_item(LanguageItem::FormatDone, vec![built], span, sugar);
        let block = hir::Block {
            label: None,
            statements: Arr::from_vec(statements),
            tail: Some(done),
        };
        self.emit_desugared(ExpressionKind::Block(block), span, sugar)
    }

    /// The function of `std` that writes a hole with `spec`, and the arguments after the value: `fill`,
    /// `align`, `sign`, `zeroPad`, `hasWidth`, `width`, `hasPrecision`, `precision`.
    fn hole_item(
        &mut self,
        spec: Option<&ast::FormatSpec>,
        span: Span,
    ) -> (LanguageItem, Vec<ExpressionId>) {
        let Some(spec) = spec else {
            return (LanguageItem::FormatDisplay, Vec::new());
        };
        let (plain, with_spec) = match spec.trait_of {
            ast::FormatTrait::Display => {
                (LanguageItem::FormatDisplay, LanguageItem::FormatDisplaySpec)
            }
            ast::FormatTrait::Debug => (LanguageItem::FormatDebug, LanguageItem::FormatDebugSpec),
            _ => return (LanguageItem::FormatSpec, Vec::new()),
        };
        if spec.form == ast::Form::Alternate {
            return (LanguageItem::FormatSpec, Vec::new());
        }
        let nothing = ast::FormatSpec {
            trait_of: spec.trait_of,
            ..Default::default()
        };
        if *spec == nothing {
            return (plain, Vec::new());
        }

        let align = match spec.align {
            None => 0,
            Some(ast::FormatAlign::Left) => 1,
            Some(ast::FormatAlign::Center) => 2,
            Some(ast::FormatAlign::Right) => 3,
        };
        let mut arguments = vec![
            self.literal_argument(Literal::Char(spec.fill.unwrap_or(' ')), span),
            self.literal_argument(Literal::Uint(align), span),
            self.literal_argument(Literal::Bool(spec.sign == ast::Sign::Always), span),
            self.literal_argument(Literal::Bool(spec.zeros == ast::Zeros::Pad), span),
        ];
        for count in [&spec.width, &spec.precision] {
            arguments.push(self.literal_argument(Literal::Bool(count.is_some()), span));
            arguments.push(match count {
                Some(ast::FormatCount::Value(value)) => self.expression(*value),
                Some(ast::FormatCount::Number(number)) => {
                    self.literal_argument(Literal::Uint(u128::from(*number)), span)
                }
                None => self.literal_argument(Literal::Uint(0), span),
            });
        }
        (with_spec, arguments)
    }

    fn literal_argument(&mut self, literal: Literal, span: Span) -> ExpressionId {
        self.emit_desugared(ExpressionKind::Literal(literal), span, DesugarKind::Format)
    }

    /// The calls of a block that is one bare path, unless the path is a value by what it resolves to.
    fn shorthand(&mut self, binding: hir::LocalId, body: ExpressionId) -> Option<hir::Shorthand> {
        let ExpressionKind::Block(block) = &self.top().builder.node(body).kind else {
            return None;
        };
        let tail = block.tail.filter(|_| block.statements.is_empty())?;
        let expression = self.top().builder.node(tail);
        let span = expression.span;
        let ExpressionKind::Path(path) = &expression.kind else {
            return None;
        };
        if matches!(
            path.resolution,
            Resolution::Local(_) | Resolution::ThisValue | Resolution::Error
        ) {
            return None;
        }
        let argument = hir::Argument {
            name: None,
            value: self.read_local(binding, span, DesugarKind::Shorthand),
        };
        let mut call = |arguments| {
            let kind = ExpressionKind::Call {
                callee: tail,
                arguments,
            };
            self.emit_desugared(kind, span, DesugarKind::Shorthand)
        };
        Some(hir::Shorthand {
            applied: call(Arr::from_vec(vec![argument])),
            alone: call(Arr::new()),
        })
    }

    /// `value?`: `match Try.branch(value) { Continue(v) => v, Break(r) => return Try.fromResidual(r) }`
    fn lower_try(&mut self, value: ast::ExpressionId, span: Span) -> ExpressionId {
        let sugar = DesugarKind::Try;
        let value = self.expression(value);
        let scrutinee = self.call_language_item(LanguageItem::TryBranch, vec![value], span, sugar);

        let continue_arm = {
            let local = self.declare_hidden("value", span);
            let pattern =
                self.language_variant_pattern(LanguageItem::ControlFlowContinue, local, span);
            let body = self.read_local(local, span, sugar);
            hir::Arm {
                pattern,
                guard: None,
                body,
                span,
            }
        };
        let break_arm = {
            let local = self.declare_hidden("residual", span);
            let pattern =
                self.language_variant_pattern(LanguageItem::ControlFlowBreak, local, span);
            let residual = self.read_local(local, span, sugar);
            let converted =
                self.call_language_item(LanguageItem::TryFromResidual, vec![residual], span, sugar);
            let body = self.emit_desugared(ExpressionKind::Return(Some(converted)), span, sugar);
            hir::Arm {
                pattern,
                guard: None,
                body,
                span,
            }
        };

        self.emit_desugared(
            ExpressionKind::Match {
                scrutinee,
                arms: Arr::from_array([continue_arm, break_arm]),
            },
            span,
            sugar,
        )
    }

    fn number(&mut self, value: i64, span: Span, sugar: DesugarKind) -> ExpressionId {
        self.emit_desugared(ExpressionKind::Literal(Literal::Int(value)), span, sugar)
    }

    /// Whether `id` is written as `0`: a `const` that is zero is not seen.
    pub(crate) fn is_literal_zero(&self, id: ast::ExpressionId) -> bool {
        self.cx.krate.expressions().get(id).is_ok_and(|node| {
            matches!(
                &node.kind,
                Syntax::Literal(Literal::Int(0) | Literal::Uint(0))
            ) || matches!(
                &node.kind,
                Syntax::Literal(Literal::Suffixed(number))
                    if matches!(number.value, NumberValue::Int(0) | NumberValue::Uint(0))
            )
        })
    }

    fn span_of_ast(&self, id: ast::ExpressionId, or: Span) -> Span {
        self.cx
            .krate
            .expressions()
            .get(id)
            .map_or(or, |node| node.span)
    }

    pub(crate) fn read_local(
        &mut self,
        local: hir::LocalId,
        span: Span,
        sugar: DesugarKind,
    ) -> ExpressionId {
        let path = Path::new(Resolution::Local(local), span);
        self.emit_desugared(ExpressionKind::Path(path), span, sugar)
    }

    /// `Variant(local)` for a variant the compiler names.
    pub(crate) fn language_variant_pattern(
        &mut self,
        item: LanguageItem,
        local: hir::LocalId,
        span: Span,
    ) -> hir::PatternId {
        let binding = self.top().builder.pattern(
            hir::PatternKind::Binding {
                local,
                mutable: ast::Mutable::Immut,
                sub: None,
            },
            span,
        );
        self.variant_pattern(item, Some(binding), span)
    }

    pub(crate) fn variant_pattern(
        &mut self,
        item: LanguageItem,
        payload: Option<hir::PatternId>,
        span: Span,
    ) -> hir::PatternId {
        let fields = payload.map(|pattern| hir::PatternFields {
            fields: Arr::from_array([hir::PatternField {
                name: None,
                pattern,
            }]),
            rest: ast::RestMarker::Absent,
        });
        self.top().builder.pattern(
            hir::PatternKind::Path {
                path: Path::new(Resolution::Language(item), span),
                inferred: false,
                fields,
            },
            span,
        )
    }

    /// `Fn{..}` or the item closure of a generator: a body of its own that reads the enclosing body through
    /// captures. `build` declares the parameters and lowers the value inside the new body.
    pub(crate) fn closure_like(
        &mut self,
        spec: ClosureSpec<'_>,
        span: Span,
        build: impl FnOnce(&mut Self) -> ExpressionId,
    ) -> ExpressionId {
        let id = self.next_body_id();
        self.push_body(id, hir::BodyKind::Closure, span);
        // a weak capture is a capture even when the body does not read the name
        for name in spec.weak {
            self.variable(&name.str, name.span);
        }
        let value = build(self);
        let value = self.destructure_parameters(value, span);

        let entries = std::mem::take(&mut self.top().captures);
        let typed = std::mem::take(&mut self.top().parameter_types);
        let body = self.pop_body(value);
        let parameters: Arr<LocalId> = self
            .cx
            .hir
            .body(body)
            .map(|body| Arr::from_slice(body.parameters()))
            .unwrap_or_default();
        let parameter_types = parameters
            .iter()
            .map(|parameter| {
                let written = typed.iter().find(|(local, _)| local == parameter);
                written.map(|(_, ty)| ty.clone())
            })
            .collect();

        let captures = entries
            .into_iter()
            .map(|entry| {
                let weak = spec.weak.iter().any(|name| name.str == entry.name);
                let mode = if weak {
                    CaptureMode::Weak
                } else if spec.capture == Capture::Move {
                    CaptureMode::Move
                } else {
                    CaptureMode::Inferred
                };
                hir::Capture {
                    source: entry.source,
                    mode,
                }
            })
            .collect();

        self.emit(
            ExpressionKind::Closure(hir::Closure {
                kind: spec.kind,
                asyncness: spec.asyncness,
                captures: Arr::from_vec(captures),
                parameters,
                parameter_types: Arr::from_vec(parameter_types),
                body,
            }),
            span,
        )
    }

    /// Takes the pattern parameters apart: `{ pattern := argument; value }`.
    fn destructure_parameters(&mut self, value: ExpressionId, span: Span) -> ExpressionId {
        let destructures = std::mem::take(&mut self.top().destructures);
        if destructures.is_empty() {
            return value;
        }
        let statements = destructures
            .into_iter()
            .map(|(pattern, local)| {
                let initializer = self.read_local(local, span, DesugarKind::ClosureParameter);
                hir::Statement::new(
                    hir::StatementKind::Let {
                        pattern,
                        r#type: None,
                        initializer,
                    },
                    span,
                )
            })
            .collect();
        self.emit_desugared(
            ExpressionKind::Block(hir::Block {
                label: None,
                statements: Arr::from_vec(statements),
                tail: Some(value),
            }),
            span,
            DesugarKind::ClosureParameter,
        )
    }

    /// `Fn{it + 1}`: the one parameter is called `it`.
    pub(crate) fn implicit_parameter(&mut self, span: Span) {
        let name = Ident {
            span,
            str: utils::collections::shared_str::SharedStr::new("it"),
        };
        let local = self.top().builder.param(name.clone(), ast::Mutable::Immut);
        self.bind(&SharedStr::new("it"), local, span);
    }

    /// A parameter of a closure: a name, or `_`. Closure parameters have no destructuring in the HIR.
    pub(crate) fn closure_parameter(&mut self, pattern: &ast::DeclarePattern, span: Span) {
        let mutable = crate::function::mutability(pattern.modifier);
        match &pattern.kind {
            ast::DeclareKind::Variable(name) => {
                let local = self.top().builder.param(name.clone(), mutable);
                self.bind(&name.str, local, name.span);
                self.parameter_type(local, pattern);
            }
            ast::DeclareKind::Discard => {
                let local = self.discarded_parameter(span);
                self.parameter_type(local, pattern);
            }
            _ => {
                let name = Ident {
                    span,
                    str: utils::collections::shared_str::SharedStr::new("argument"),
                };
                let local = self.top().builder.param(name, ast::Mutable::Immut);
                self.parameter_type(local, pattern);
                let pattern = self.declare_pattern(pattern, span);
                self.top().destructures.push((pattern, local));
            }
        }
    }

    fn discarded_parameter(&mut self, span: Span) -> LocalId {
        let name = Ident {
            span,
            str: utils::collections::shared_str::SharedStr::new("_"),
        };
        self.top().builder.param(name, ast::Mutable::Immut)
    }

    fn parameter_type(&mut self, local: LocalId, pattern: &ast::DeclarePattern) {
        if let Some(node) = &pattern.ty {
            let ty = self.lower_type(node);
            self.top().parameter_types.push((local, ty));
        }
    }

    /// `[for i, el in xs => f(el)]`
    fn generator(&mut self, generator: &ast::Generator, span: Span) -> ExpressionId {
        let source = self.expression(generator.source);
        let item = generator.body.map(|body| {
            let spec = ClosureSpec {
                kind: ClosureKind::Generator,
                asyncness: Asyncness::Sync,
                capture: Capture::Borrow,
                weak: &[],
            };
            self.closure_like(spec, span, |lowerer| {
                if let Some(index) = &generator.index {
                    lowerer.closure_parameter(index, span);
                }
                if let Some(element) = &generator.element {
                    lowerer.closure_parameter(element, span);
                }
                lowerer.expression(body)
            })
        });
        self.emit_desugared(
            ExpressionKind::Generator { source, item },
            span,
            DesugarKind::Generator,
        )
    }

    fn lower_for(&mut self, node: &ast::For, span: Span) -> ExpressionId {
        let label = node
            .label
            .as_ref()
            .map(|label| self.top().builder.label(label.name.clone()));
        let limit = node
            .limit
            .as_ref()
            .map(|limit| self.rounds_left(limit, span));
        self.top().targets.push(Target {
            name: node.label.as_ref().map(|label| label.name.str.clone()),
            label,
            kind: match node.kind {
                ForKind::Loop => TargetKind::Loop,
                _ => TargetKind::HeadedLoop,
            },
        });
        let left = limit.as_ref().map(|(left, _)| *left);
        let (looped, binding) = match &node.kind {
            ForKind::Loop => {
                let body = self.limited(left, node.body, span);
                (body, None)
            }
            ForKind::While(condition) => {
                (self.lower_while(*condition, left, node.body, span), None)
            }
            ForKind::Foreach {
                index,
                element,
                collection,
            } => {
                let (looped, iterator) =
                    self.lower_foreach(index.as_ref(), element, *collection, left, node.body, span);
                (looped, Some(iterator))
            }
        };
        self.top().targets.pop();

        // outside the loop, so a `break` in it is one of the loop around
        let otherwise = node
            .limit
            .as_ref()
            .map(|limit| self.otherwise(limit, binding.is_some(), span));
        let body = looped;
        let looped = ExpressionKind::Loop {
            label,
            body,
            otherwise,
        };
        let looped = match node.kind {
            ForKind::Loop => self.emit(looped, span),
            ForKind::While(_) => self.emit_desugared(looped, span, DesugarKind::WhileLoop),
            ForKind::Foreach { .. } => self.emit_desugared(looped, span, DesugarKind::ForLoop),
        };

        let mut statements = Vec::new();
        statements.extend(binding);
        let sugar = match &node.kind {
            ForKind::Foreach { .. } => DesugarKind::ForLoop,
            _ => DesugarKind::LimitedLoop,
        };
        statements.extend(limit.map(|(_, declared)| declared));
        if statements.is_empty() {
            return looped;
        }
        self.emit_desugared(
            ExpressionKind::Block(hir::Block {
                label: None,
                statements: Arr::from_vec(statements),
                tail: Some(looped),
            }),
            span,
            sugar,
        )
    }

    /// `mut rounds uint := n`, the rounds a limited loop has left.
    fn rounds_left(&mut self, limit: &ast::Limit, span: Span) -> (hir::LocalId, hir::Statement) {
        let rounds = self.expression(limit.rounds);
        let local = self.top().builder.local_read(rounds);
        let zero_constant = local.is_some_and(|local| self.is_zero_constant(local));
        if zero_constant || self.is_literal_zero(limit.rounds) {
            let span = self.span_of_ast(limit.rounds, span);
            self.cx.warning(LowerFaultKind::ZeroLimit, span);
        }
        let left = self.declare_hidden("rounds", span);
        let pattern = self.top().builder.pattern(
            hir::PatternKind::Binding {
                local: left,
                mutable: ast::Mutable::Mut,
                sub: None,
            },
            span,
        );
        let uint = hir::Type {
            kind: hir::TypeKind::Path(Path::new(Resolution::Primitive(InternalType::Uint), span)),
            span,
        };
        let declared = hir::Statement::new(
            hir::StatementKind::Let {
                pattern,
                r#type: Some(uint),
                initializer: rounds,
            },
            span,
        );
        (left, declared)
    }

    /// The `else` of a limited loop, with `it` for a loop over items.
    fn otherwise(&mut self, limit: &ast::Limit, items: bool, span: Span) -> hir::Otherwise {
        let targets = self.top().targets.len();
        let around = self.top().limit_else.replace(targets);
        let (binding, body) = if items {
            let (binding, body) = self.variant_block(None, limit.otherwise, span);
            (Some(binding), body)
        } else {
            (
                None,
                self.scoped(|lowerer| lowerer.body_block(limit.otherwise)),
            )
        };
        self.top().limit_else = around;
        hir::Otherwise { binding, body }
    }

    /// The body of a round: `if rounds == 0 { overrun }`, then one round less, then what is written. Without
    /// a limit it is what is written.
    fn limited(
        &mut self,
        left: Option<hir::LocalId>,
        body: ast::BodyId,
        span: Span,
    ) -> ExpressionId {
        let Some(left) = left else {
            return self.body_block(body);
        };
        self.counted(left, None, span, |lowerer| lowerer.body_block(body))
    }

    /// `{ if left == 0 { overrun item }; left = left - 1; round }`
    fn counted(
        &mut self,
        left: hir::LocalId,
        item: Option<hir::LocalId>,
        span: Span,
        round: impl FnOnce(&mut Self) -> ExpressionId,
    ) -> ExpressionId {
        let sugar = DesugarKind::LimitedLoop;
        let read = self.read_local(left, span, sugar);
        let zero = self.number(0, span, sugar);
        let spent = self.emit_desugared(
            ExpressionKind::Binary {
                operator: ast::BinaryOperatorKind::Eq,
                left: read,
                right: zero,
            },
            span,
            sugar,
        );
        let item = item.map(|item| self.read_local(item, span, sugar));
        let overrun = self.emit_desugared(ExpressionKind::Overrun(item), span, sugar);
        let check = self.emit_desugared(
            ExpressionKind::If {
                condition: spent,
                then: overrun,
                otherwise: None,
            },
            span,
            sugar,
        );
        let place = self.read_local(left, span, sugar);
        let read = self.read_local(left, span, sugar);
        let one = self.number(1, span, sugar);
        let less = self.emit_desugared(
            ExpressionKind::Binary {
                operator: ast::BinaryOperatorKind::Sub,
                left: read,
                right: one,
            },
            span,
            sugar,
        );
        let count = self.emit_desugared(
            ExpressionKind::Assign {
                left: place,
                right: less,
            },
            span,
            sugar,
        );
        let round = round(self);
        let statements = [check, count]
            .map(|value| hir::Statement::new(hir::StatementKind::Expression(value), span));
        self.emit_desugared(
            ExpressionKind::Block(hir::Block {
                label: None,
                statements: Arr::from_array(statements),
                tail: Some(round),
            }),
            span,
            sugar,
        )
    }

    /// The body of `for cond { body }`: `{ if cond { body } else { break } }`
    fn lower_while(
        &mut self,
        condition: ast::ExpressionId,
        left: Option<hir::LocalId>,
        body: ast::BodyId,
        span: Span,
    ) -> ExpressionId {
        let sugar = DesugarKind::WhileLoop;
        let (condition, then) = self.scoped(|lowerer| {
            let condition = lowerer.expression(condition);
            let then = lowerer.limited(left, body, span);
            (condition, then)
        });
        let leave = self.emit_desugared(
            ExpressionKind::Break {
                label: None,
                value: None,
            },
            span,
            sugar,
        );
        let step = self.emit_desugared(
            ExpressionKind::If {
                condition,
                then,
                otherwise: Some(leave),
            },
            span,
            sugar,
        );
        self.emit_desugared(
            ExpressionKind::Block(hir::Block {
                label: None,
                statements: Arr::new(),
                tail: Some(step),
            }),
            span,
            sugar,
        )
    }

    /// `for el in xs { body }`:
    /// `{ into := xs.intoIter(); for { match into.next() { .Some(el) => body, .None => break } } }`
    fn lower_foreach(
        &mut self,
        index: Option<&ast::DeclarePattern>,
        element: &ast::DeclarePattern,
        collection: ast::ExpressionId,
        left: Option<hir::LocalId>,
        body: ast::BodyId,
        span: Span,
    ) -> (ExpressionId, hir::Statement) {
        let sugar = DesugarKind::ForLoop;

        let collection = self.expression(collection);
        let mut iterator = self.call_language_item(
            LanguageItem::IntoIteratorIntoIter,
            vec![collection],
            span,
            sugar,
        );
        if index.is_some() {
            iterator = self.call_language_item(
                LanguageItem::IteratorEnumerate,
                vec![iterator],
                span,
                sugar,
            );
        }
        let into = self.declare_hidden("iterator", span);
        let into_pattern = self.top().builder.pattern(
            hir::PatternKind::Binding {
                local: into,
                mutable: ast::Mutable::Mut,
                sub: None,
            },
            span,
        );
        let let_iterator = hir::Statement::new(
            hir::StatementKind::Let {
                pattern: into_pattern,
                r#type: None,
                initializer: iterator,
            },
            span,
        );

        let place = self.read_local(into, span, sugar);
        let borrowed = self.emit_desugared(
            ExpressionKind::AddressOf {
                mutable: ast::Mutable::Mut,
                operand: place,
            },
            span,
            sugar,
        );
        let scrutinee =
            self.call_language_item(LanguageItem::IteratorNext, vec![borrowed], span, sugar);

        let some_arm = self.scoped(|lowerer| {
            // a limited loop takes the item first: one that gets no round is `it` of the `else`
            let item = left.map(|_| lowerer.declare_hidden("item", span));
            let element = match index {
                Some(index) => {
                    let index = lowerer.declare_pattern(index, span);
                    let element = lowerer.declare_pattern(element, span);
                    let items = Arr::from_array([index, element]);
                    lowerer
                        .top()
                        .builder
                        .pattern(hir::PatternKind::Tuple(items), span)
                }
                None => lowerer.declare_pattern(element, span),
            };
            let (element, body) = match (left, item) {
                (Some(left), Some(item)) => {
                    let taken = lowerer.top().builder.pattern(
                        hir::PatternKind::Binding {
                            local: item,
                            mutable: ast::Mutable::Immut,
                            sub: None,
                        },
                        span,
                    );
                    let round = lowerer.counted(left, Some(item), span, |lowerer| {
                        let read = lowerer.read_local(item, span, sugar);
                        let written = lowerer.body_block(body);
                        let arm = hir::Arm {
                            pattern: element,
                            guard: None,
                            body: written,
                            span,
                        };
                        lowerer.emit_desugared(
                            ExpressionKind::Match {
                                scrutinee: read,
                                arms: Arr::from_array([arm]),
                            },
                            span,
                            sugar,
                        )
                    });
                    (taken, round)
                }
                _ => (element, lowerer.body_block(body)),
            };
            let pattern = lowerer.variant_pattern(LanguageItem::OptionSome, Some(element), span);
            hir::Arm {
                pattern,
                guard: None,
                body,
                span,
            }
        });
        let none_arm = {
            let pattern = self.variant_pattern(LanguageItem::OptionNone, None, span);
            let body = self.emit_desugared(
                ExpressionKind::Break {
                    label: None,
                    value: None,
                },
                span,
                sugar,
            );
            hir::Arm {
                pattern,
                guard: None,
                body,
                span,
            }
        };
        let step = self.emit_desugared(
            ExpressionKind::Match {
                scrutinee,
                arms: Arr::from_array([some_arm, none_arm]),
            },
            span,
            sugar,
        );
        let inner = self.emit_desugared(
            ExpressionKind::Block(hir::Block {
                label: None,
                statements: Arr::new(),
                tail: Some(step),
            }),
            span,
            sugar,
        );
        (inner, let_iterator)
    }
}
