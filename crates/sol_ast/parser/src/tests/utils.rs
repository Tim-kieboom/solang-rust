//! Shared test harness: a minimal "parser" that is only a cursor and a depth guard.

use ast::{
    ArrayKind, Body, BodyId, DeclareKind, DeclarePattern, Expression, ExpressionId, ExpressionKind,
    Function, FunctionId, FunctionKind, Generic, GenericType, Spanned, Statement, StatementId,
    StatementKind, ThisType, TypeModifier, TypeNode, TypeNodeKind, VariablePattern, VariantKind,
    Visibility,
};
use tokenizer::{
    Cursor,
    token::{Literal, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::{
    collections::{id_arena::IdArena, shared_str::SharedStrFactory},
    span::{FileId, Span},
};

use crate::{
    AbortResult, Depth, ExpressionHost, Fault, FaultCursor, HasCursor, StatementHost, call_args,
    expression,
};

pub struct Host<'source, 'sinks> {
    pub cur: FaultCursor<'source, 'sinks>,
    pub depth: Depth,
    pub exprs: IdArena<ExpressionId, Expression>,
    pub statements: IdArena<StatementId, Statement>,
    pub bodies: IdArena<BodyId, Body>,
    pub functions: IdArena<FunctionId, Function>,
}

impl<'source, 'sinks> StatementHost<'source, 'sinks> for Host<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId {
        self.statements.alloc(statement)
    }

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId {
        self.bodies.alloc_new(|id| Body {
            id,
            span,
            statements: utils::collections::array::Arr::from_vec(statements),
        })
    }

    fn alloc_function(&mut self, function: Function) -> FunctionId {
        self.functions.alloc(function)
    }

    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind {
        self.exprs.force_get(id).kind.clone()
    }

    fn add_attributes(&mut self, id: StatementId, attributes: Vec<ast::Attribute>) -> bool {
        crate::add_attributes_to(&mut self.statements, &mut self.functions, id, attributes)
    }
}

impl<'source, 'sinks> Host<'source, 'sinks> {
    pub fn show_expression(&self, id: ExpressionId) -> String {
        show(&self.exprs, id)
    }

    pub fn show_statement(&self, id: StatementId) -> String {
        let expression = |id| self.show_expression(id);
        match &self.statements.force_get(id).kind {
            StatementKind::Expression {
                value,
                ends_semicolon,
            } => format!(
                "(expr{} {})",
                if *ends_semicolon { ";" } else { "" },
                expression(*value)
            ),
            StatementKind::Assign {
                left,
                operator,
                right,
            } => {
                let operator = match operator {
                    ast::AssignOperator::Assign => String::new(),
                    other => format!("{} ", other.as_str()),
                };
                format!(
                    "(assign {operator}{} {})",
                    expression(*left),
                    expression(*right)
                )
            }
            StatementKind::Return { value } => match value {
                Some(value) => format!("(return {})", expression(*value)),
                None => "(return)".to_string(),
            },
            StatementKind::ExternBlock(block) => format!("(extern {})", block.functions.len()),
            StatementKind::Declare(declare) => {
                let visibility = show_visibility(declare.visibility);
                format!(
                    "(declare {visibility}{} {})",
                    show_pattern(&declare.pattern),
                    expression(declare.right)
                )
            }
            StatementKind::Function(id) => self.show_function(*id),
            StatementKind::Import => "(import)".to_string(),
            StatementKind::Struct(node) => {
                let generics: Vec<_> = node
                    .generics
                    .iter()
                    .map(|generic| match generic {
                        Generic::Type(GenericType { name, bounds, .. }) => {
                            let bounds: Vec<_> = bounds.iter().map(show_type).collect();
                            if bounds.is_empty() {
                                name.as_str().to_string()
                            } else {
                                format!("{}:{}", name.as_str(), bounds.join("+"))
                            }
                        }
                        Generic::Lifetime(lifetime) => {
                            format!("'{}", lifetime.name.as_str())
                        }
                    })
                    .collect();
                let generics = if generics.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", generics.join(","))
                };
                let fields: Vec<_> = node
                    .fields
                    .iter()
                    .map(|field| {
                        let write = match field.write_visibility {
                            Visibility::Private => String::new(),
                            other => format!(
                                "mut{} ",
                                show_visibility(other).trim_end().trim_start_matches("pub")
                            ),
                        };
                        let default = match field.default {
                            Some(default) => format!("={}", expression(default)),
                            None => String::new(),
                        };
                        format!(
                            "{}{write}{}:{}{default}",
                            show_visibility(field.visibility),
                            field.name.as_str(),
                            show_type(&field.ty)
                        )
                    })
                    .collect();
                format!(
                    "(struct {}{}{generics} {})",
                    show_visibility(node.visibility),
                    node.name.as_str(),
                    fields.join(" ")
                )
            }
            StatementKind::Union(node) => {
                let variants: Vec<_> = node
                    .variants
                    .iter()
                    .map(|variant| match &variant.kind {
                        VariantKind::Unit => variant.name.as_str().to_string(),
                        VariantKind::Tuple(types) => {
                            let types: Vec<_> =
                                types.iter().map(|item| show_type(&item.ty)).collect();
                            format!("{}({})", variant.name.as_str(), types.join(","))
                        }
                        VariantKind::Named(fields) => {
                            let fields: Vec<_> = fields
                                .iter()
                                .map(|field| {
                                    format!("{}:{}", field.name.as_str(), show_type(&field.ty))
                                })
                                .collect();
                            format!("{}{{{}}}", variant.name.as_str(), fields.join(","))
                        }
                    })
                    .collect();
                format!(
                    "(union {}{} {})",
                    show_visibility(node.visibility),
                    node.name.as_str(),
                    variants.join(" ")
                )
            }
            StatementKind::Trait(node) => {
                let methods: Vec<_> = node
                    .methods
                    .iter()
                    .map(|method| {
                        let signature = &method.signature;
                        let mut parameters = vec![];
                        if let Some(this) = this_parameter_text(signature) {
                            parameters.push(this);
                        }
                        for parameter in signature.parameters.iter() {
                            parameters.push(format!(
                                "{}:{}",
                                parameter.name.as_str(),
                                show_type(&parameter.ty)
                            ));
                        }
                        let body = match method.body {
                            Some(body) => format!(" {}", self.show_body(body)),
                            None => String::new(),
                        };
                        format!(
                            "{}({}) {}{body}",
                            signature.name.as_str(),
                            parameters.join(", "),
                            show_type(&signature.return_type)
                        )
                    })
                    .collect();
                format!(
                    "(trait {}{} [{}])",
                    show_visibility(node.visibility),
                    node.name.as_str(),
                    methods.join("; ")
                )
            }
            StatementKind::Enum(node) => {
                let variants: Vec<_> = node
                    .variants
                    .iter()
                    .map(|variant| match variant.value {
                        Some(value) => format!("{}={}", variant.name.as_str(), expression(value)),
                        None => variant.name.as_str().to_string(),
                    })
                    .collect();
                let representation = match &node.representation {
                    Some(ty) => format!(" as {}", show_type(ty)),
                    None => String::new(),
                };
                format!(
                    "(enum {}{}{representation} {})",
                    show_visibility(node.visibility),
                    node.name.as_str(),
                    variants.join(" ")
                )
            }
            StatementKind::Impl(node) => {
                let traits: Vec<_> = node.traits.iter().map(show_type).collect();
                format!("(impl {} {})", show_type(&node.receiver), traits.join(" "))
            }
            StatementKind::TypeAlias(node) => {
                let distinct = if node.alias.is_distinct() {
                    "distinct "
                } else {
                    ""
                };
                let limit = match node.limit {
                    Some(limit) => format!(" limit {}", expression(limit)),
                    None => String::new(),
                };
                format!(
                    "(type {}{} {distinct}{}{limit})",
                    show_visibility(node.visibility),
                    node.name.as_str(),
                    show_type(&node.ty)
                )
            }
        }
    }

    pub fn show_body(&self, id: BodyId) -> String {
        let body = self.bodies.force_get(id);
        let statements: Vec<_> = body
            .statements
            .iter()
            .map(|id| self.show_statement(*id))
            .collect();
        format!("{{{}}}", statements.join(" "))
    }

    /// `(fn [vis] [const] [Type::]name<T:A+B>(a:int, b:int=1, this) -> ret {body})`
    pub fn show_function(&self, id: FunctionId) -> String {
        let function = self.functions.force_get(id);
        let signature = &function.signature;
        let mut out = String::from("(fn ");
        out += &show_visibility(signature.visibility);
        match signature.modifier {
            TypeModifier::Comptime => out += "const ",
            TypeModifier::Mut => out += "mut ",
            TypeModifier::Immut => out += "immut ",
        }

        if let FunctionKind::Method { ty, .. } | FunctionKind::Cast { ty } = &signature.kind {
            out += &format!("{}::", show_type(ty));
        }
        out += signature.name.as_str();

        if !signature.generics.is_empty() {
            let generics: Vec<_> = signature
                .generics
                .iter()
                .map(|generic| match generic {
                    Generic::Type(GenericType { name, bounds, .. }) => {
                        let bounds: Vec<_> = bounds.iter().map(show_type).collect();
                        if bounds.is_empty() {
                            name.as_str().to_string()
                        } else {
                            format!("{}:{}", name.as_str(), bounds.join("+"))
                        }
                    }
                    Generic::Lifetime(lifetime) => {
                        format!("'{}", lifetime.name.as_str())
                    }
                })
                .collect();
            out += &format!("<{}>", generics.join(","));
        }

        let mut parameters = vec![];
        if let Some(this) = this_parameter_text(signature) {
            parameters.push(this);
        }
        for parameter in signature.parameters.iter() {
            let default = match parameter.default {
                Some(default) => format!("={}", self.show_expression(default)),
                None => String::new(),
            };
            parameters.push(format!(
                "{}:{}{default}",
                parameter.name.as_str(),
                show_type(&parameter.ty)
            ));
        }

        out += &format!(
            "({}) {} {})",
            parameters.join(", "),
            show_type(&signature.return_type),
            self.show_body(function.body)
        );
        out
    }
}

fn show_visibility(visibility: Visibility) -> String {
    match visibility {
        Visibility::Private => String::new(),
        Visibility::Pub => "pub ".to_string(),
        Visibility::PubCrate => "pub(crate) ".to_string(),
        Visibility::PubThis => "pub(this) ".to_string(),
    }
}

pub fn show_pattern(pattern: &DeclarePattern) -> String {
    let modifier = match pattern.modifier {
        TypeModifier::Mut => "mut ",
        TypeModifier::Comptime => "const ",
        TypeModifier::Immut => "",
    };
    let kind = match &pattern.kind {
        DeclareKind::Discard => "_".to_string(),
        DeclareKind::Variable(name) => name.as_str().to_string(),
        DeclareKind::Tuple(items) => {
            let items: Vec<_> = items.iter().map(show_pattern).collect();
            format!("({})", items.join(","))
        }
        DeclareKind::Constructor {
            name,
            generics,
            fields,
            rest,
        } => {
            let generics: Vec<_> = generics.iter().map(show_type).collect();
            let generics = if generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", generics.join(","))
            };
            format!(
                "{}{generics}{}",
                name.as_str(),
                show_field_patterns(fields, *rest)
            )
        }
        DeclareKind::NamedTuple { fields, rest } => show_field_patterns(fields, *rest),
    };
    let ty = pattern
        .ty
        .as_ref()
        .map(|ty| format!(":{}", show_type(ty)))
        .unwrap_or_default();
    format!("{modifier}{kind}{ty}")
}

fn show_field_patterns(fields: &[ast::FieldPattern], rest: ast::RestMarker) -> String {
    let mut items: Vec<_> = fields
        .iter()
        .map(|field| match (&field.name, &field.pattern) {
            (Some(name), Some(pattern)) => format!("{}:{}", name.as_str(), show_pattern(pattern)),
            (Some(name), None) => format!("{}:", name.as_str()),
            (None, Some(pattern)) => show_pattern(pattern),
            (None, None) => String::new(),
        })
        .collect();
    if rest.is_present() {
        items.push("..".to_string());
    }
    format!("({})", items.join(","))
}

pub fn show_type(ty: &TypeNode) -> String {
    match &ty.kind {
        TypeNodeKind::Custom(name) => name.to_string(),
        TypeNodeKind::Internal(internal) => internal.as_str().to_string(),
        TypeNodeKind::Generic { name, args } => {
            let args: Vec<_> = args
                .iter()
                .map(|generic| match generic {
                    ast::GenericTypeKind::Type(type_node) => show_type(type_node),
                    ast::GenericTypeKind::Lifetime(lifetime) => format!("'{}", lifetime.name),
                    ast::GenericTypeKind::Binding { name, ty } => {
                        format!("{}={}", &*name.str, show_type(ty))
                    }
                })
                .collect();

            format!("{}<{}>", &**name, args.join(","))
        }
        TypeNodeKind::Ref {
            lifetime,
            mutable,
            inner,
        } => {
            let lifetime = lifetime.as_ref().map_or(String::new(), |lifetime| {
                format!("'{} ", lifetime.name.as_str())
            });
            format!(
                "&{lifetime}{}{}",
                if mutable.is_mut() { "mut " } else { "" },
                show_type(inner)
            )
        }
        TypeNodeKind::Pointer(inner) => format!("*{}", show_type(inner)),
        TypeNodeKind::Function {
            kind, params, ret, ..
        } => format!(
            "{}({}){}",
            &**kind,
            params.iter().map(show_type).collect::<Vec<_>>().join(","),
            ret.as_ref()
                .map(|ret| format!(" {}", show_type(ret)))
                .unwrap_or_default()
        ),
        TypeNodeKind::Weak(inner) => format!("weak {}", show_type(inner)),
        TypeNodeKind::Option(inner) => format!("?{}", show_type(inner)),
        TypeNodeKind::View { inner, lifetimes } => {
            let lifetimes: Vec<_> = lifetimes
                .iter()
                .map(|lifetime| format!("'{}", lifetime.name.as_str()))
                .collect();
            match lifetimes.len() {
                0 => format!("{}&", show_type(inner)),
                1 => format!("{}&{}", show_type(inner), lifetimes[0]),
                _ => format!("{}&[{}]", show_type(inner), lifetimes.join(",")),
            }
        }
        TypeNodeKind::Dyn(bounds) | TypeNodeKind::Impl(bounds) => {
            let keyword = if matches!(ty.kind, TypeNodeKind::Dyn(_)) {
                "dyn"
            } else {
                "impl"
            };
            let bounds: Vec<_> = bounds.iter().map(show_type).collect();
            format!("{keyword} {}", bounds.join("+"))
        }
        TypeNodeKind::Tuple(items) => {
            let items: Vec<_> = items.iter().map(show_type).collect();
            format!("({})", items.join(","))
        }
        TypeNodeKind::NamedTuple(fields) => {
            let fields: Vec<_> = fields
                .iter()
                .map(|field| format!("{}:{}", field.name.as_str(), show_type(&field.ty)))
                .collect();
            format!("({})", fields.join(","))
        }
        TypeNodeKind::Array {
            kind,
            lifetime,
            element,
        } => {
            let lifetime = lifetime.as_ref().map_or(String::new(), |lifetime| {
                format!("'{}", lifetime.name.as_str())
            });
            let kind = match kind {
                ArrayKind::Fixed(length) => length.to_string(),
                ArrayKind::Inferred => "_".to_string(),
                ArrayKind::NoLen => String::new(),
                ArrayKind::RefSlice => format!("&{lifetime}"),
                ArrayKind::MutRefSlice => format!(
                    "&{lifetime}{}",
                    if lifetime.is_empty() { "mut" } else { " mut" }
                ),
                ArrayKind::Dynamic => "dyn".to_string(),
                ArrayKind::Unsized => "..".to_string(),
            };
            format!("[{kind}]{}", show_type(element))
        }
    }
}

impl<'src, 'a> ExpressionHost<'src, 'a> for Host<'src, 'a> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId {
        self.exprs.alloc(expression)
    }

    fn span_of(&mut self, id: ExpressionId) -> Span {
        self.exprs.force_get(id).span
    }

    fn closure_block(&mut self) -> AbortResult<crate::ClosureParts> {
        Err(crate::support::fault_here(
            &mut self.cur,
            crate::FaultKind::ExpectedItem,
        ))
    }

    fn variant_block(&mut self) -> AbortResult<(Option<tokenizer::token::Ident>, ast::BodyId)> {
        Err(crate::support::fault_here(
            &mut self.cur,
            crate::FaultKind::ExpectedItem,
        ))
    }

    /// Minimal leaves, enough to exercise the machinery: numbers, `true`/`false`, names, `name(args)`,
    /// `(expr)`, `()`.
    fn primary(&mut self) -> AbortResult<ExpressionId> {
        let token = self.cur.token().clone();
        let kind = match &token.kind {
            TokenKind::Literal(literal) => {
                self.cur.bump();
                ExpressionKind::Literal(literal.clone())
            }
            TokenKind::Keyword(Keyword::True) => {
                self.cur.bump();
                ExpressionKind::Literal(Literal::Bool(true))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.cur.bump();
                ExpressionKind::Literal(Literal::Bool(false))
            }
            TokenKind::Ident(name) => {
                self.cur.bump();
                if self.cur.at_symbol(Symbol::RoundOpen) && !self.cur.endline_before() {
                    let args = call_args(self)?;
                    ExpressionKind::Call {
                        name: name.clone(),
                        generics: utils::collections::array::Arr::new(),
                        args,
                        callee: None,
                    }
                } else {
                    ExpressionKind::Binding(VariablePattern::Variable(name.clone()))
                }
            }
            TokenKind::Symbol(Symbol::RoundOpen) => {
                self.cur.bump();
                if self.cur.eat_symbol(Symbol::RoundClose) {
                    ExpressionKind::None
                } else {
                    let inner = expression(self)?;
                    crate::expect_symbol(&mut self.cur, Symbol::RoundClose)?;
                    return Ok(inner);
                }
            }
            _ => {
                return Err(crate::expected(&mut self.cur, "an expression"));
            }
        };

        Ok(self.exprs.alloc(Spanned::new(kind, token.span)))
    }
}

/// S-expression text of an expression, so a test can assert a whole tree in one line:
/// `(+ a (* b c))`, `(.. a b)`, `(call f x y)`, `(call m recv x)`.
pub fn show(exprs: &IdArena<ExpressionId, Expression>, id: ExpressionId) -> String {
    let s = |id| show(exprs, id);
    let opt = |id: Option<ExpressionId>| id.map(s).unwrap_or_else(|| "_".to_string());
    match &exprs.force_get(id).kind {
        ExpressionKind::None => "()".into(),
        ExpressionKind::Literal(Literal::Uint(v)) => v.to_string(),
        ExpressionKind::Literal(Literal::Int(v)) => v.to_string(),
        ExpressionKind::Literal(Literal::Float(v)) => format!("{v:?}"),
        ExpressionKind::Literal(Literal::Bool(v)) => v.to_string(),
        ExpressionKind::Literal(_) => "lit".into(),
        ExpressionKind::Binding(VariablePattern::Variable(name)) => name.as_str().to_string(),
        ExpressionKind::Binding(VariablePattern::Discard) => "_".into(),
        ExpressionKind::Unary { left, operator } => {
            let name = match operator.kind {
                ast::UnaryOperatorKind::Negative => "neg",
                ast::UnaryOperatorKind::Not => "not",
            };
            format!("({name} {})", s(*left))
        }
        ExpressionKind::Binary {
            left,
            operator,
            right,
        } => format!("({} {} {})", operator.kind.as_str(), s(*left), s(*right)),
        ExpressionKind::Ref { left, mutable } => {
            format!(
                "({} {})",
                if mutable.is_mut() { "refmut" } else { "ref" },
                s(*left)
            )
        }
        ExpressionKind::Deref(inner) => format!("(deref {})", s(*inner)),
        ExpressionKind::Range { start, end, kind } => {
            format!("({} {} {})", kind.symbol(), opt(*start), opt(*end))
        }
        ExpressionKind::Index { target, index } => format!("(idx {} {})", s(*target), s(*index)),
        ExpressionKind::Field { target, name } => format!("(. {} {})", s(*target), name.as_str()),
        ExpressionKind::Try(inner) => format!("(? {})", s(*inner)),
        ExpressionKind::Is {
            value,
            pattern,
            kind,
        } => format!(
            "({} {} {})",
            if *kind == ast::IsKind::IsNot {
                "is-not"
            } else {
                "is"
            },
            s(*value),
            show_match_pattern(pattern)
        ),
        ExpressionKind::Copy(inner) => format!("(copy {})", s(*inner)),
        ExpressionKind::Call {
            name, args, callee, ..
        } => {
            let mut parts = vec!["call".to_string(), name.as_str().to_string()];
            if let Some(callee) = callee {
                parts.push(s(*callee));
            }
            for arg in args.iter() {
                let value = s(arg.value);
                match &arg.name {
                    Some(name) => parts.push(format!("{}:{value}", name.as_str())),
                    None => parts.push(value),
                }
            }
            format!("({})", parts.join(" "))
        }
        ExpressionKind::Cast { ty, value } => match value {
            Some(value) => format!("(cast {} {})", show_type(ty), s(*value)),
            None => format!("(cast {})", show_type(ty)),
        },
        ExpressionKind::Match(node) => {
            let mut parts = vec!["match".to_string(), s(node.subject)];
            for arm in node.arms.iter() {
                let guard = match arm.guard {
                    Some(guard) => format!(" if {}", s(guard)),
                    None => String::new(),
                };
                parts.push(format!(
                    "[{}{guard} => {}]",
                    show_match_pattern(&arm.pattern),
                    s(arm.body)
                ));
            }
            format!("({})", parts.join(" "))
        }
        ExpressionKind::Break { label, value } => {
            let mut parts = vec!["Break".to_string()];
            parts.extend(
                label
                    .iter()
                    .map(|label| format!("'{}", label.name.as_str())),
            );
            parts.extend(value.map(s));
            if parts.len() == 1 {
                parts.remove(0)
            } else {
                format!("({})", parts.join(" "))
            }
        }
        ExpressionKind::Continue { label } => match label {
            Some(label) => format!("(Continue '{})", label.name.as_str()),
            None => "Continue".to_string(),
        },
        other => format!("{other:?}"),
    }
}

fn show_literal(literal: &Literal) -> String {
    match literal {
        Literal::Uint(v) => v.to_string(),
        Literal::Int(v) => v.to_string(),
        Literal::Float(v) => format!("{v:?}"),
        Literal::Suffixed(v) => format!("{v:?}"),
        Literal::Bytes(v) => format!("{v:?}"),
        Literal::Bool(v) => v.to_string(),
        Literal::Char(v) => format!("{v:?}"),
        Literal::String(_) => "str".to_string(),
    }
}

pub fn show_match_pattern(pattern: &ast::MatchPattern) -> String {
    use ast::MatchPatternKind;
    match &pattern.kind {
        MatchPatternKind::Wildcard => "_".to_string(),
        MatchPatternKind::Binding(name) => name.as_str().to_string(),
        MatchPatternKind::Literal(literal) => show_literal(literal),
        MatchPatternKind::Range { start, end, kind } => format!(
            "{}{}{}",
            start.as_ref().map(show_literal).unwrap_or_default(),
            kind.symbol(),
            end.as_ref().map(show_literal).unwrap_or_default()
        ),
        MatchPatternKind::Tuple(items) => {
            let items: Vec<_> = items.iter().map(show_match_pattern).collect();
            format!("({})", items.join(", "))
        }
        MatchPatternKind::Slice(items) => {
            let items: Vec<_> = items
                .iter()
                .map(|item| match item {
                    ast::SlicePattern::Item(pattern) => show_match_pattern(pattern),
                    ast::SlicePattern::Rest(name) => {
                        format!("..{}", name.as_ref().map_or("", |name| name.as_str()))
                    }
                })
                .collect();
            format!("[{}]", items.join(", "))
        }
        MatchPatternKind::Or(items) => {
            let items: Vec<_> = items.iter().map(show_match_pattern).collect();
            items.join(" | ")
        }
        MatchPatternKind::MutBinding(name) => format!("mut {}", name.as_str()),
        MatchPatternKind::At { name, pattern } => {
            format!("{} @ {}", name.as_str(), show_match_pattern(pattern))
        }
        MatchPatternKind::Ref { mutable, pattern } => {
            format!(
                "&{}{}",
                if mutable.is_mut() { "mut " } else { "" },
                show_match_pattern(pattern)
            )
        }
        MatchPatternKind::NamedTuple(fields) => show_pattern_fields(fields),
        MatchPatternKind::Path {
            leading_dot,
            segments,
            fields,
        } => {
            let path: Vec<_> = segments.iter().map(|segment| segment.as_str()).collect();
            let mut out = format!("{}{}", if *leading_dot { "." } else { "" }, path.join("."));
            if let Some(fields) = fields {
                out += &show_pattern_fields(fields);
            }
            out
        }
    }
}

fn show_pattern_fields(fields: &ast::PatternFields) -> String {
    let mut items: Vec<String> = fields
        .fields
        .iter()
        .map(|field| match (&field.name, &field.pattern) {
            (Some(name), Some(pattern)) => {
                format!("{}: {}", name.as_str(), show_match_pattern(pattern))
            }
            (Some(name), None) => format!("{}:", name.as_str()),
            (None, Some(pattern)) => show_match_pattern(pattern),
            (None, None) => String::new(),
        })
        .collect();
    if fields.rest.is_present() {
        items.push("..".to_string());
    }
    format!("({})", items.join(", "))
}

impl<'src, 'a> HasCursor<'src, 'a> for Host<'src, 'a> {
    fn cursor(&mut self) -> &mut Cursor<'src, 'a, Fault> {
        &mut self.cur
    }

    fn depth(&mut self) -> &mut Depth {
        &mut self.depth
    }
}

/// Result of [`run`]: what the production returned, the faults it recorded, the tokens it left.
pub struct Run<R> {
    pub result: R,
    pub faults: Vec<Fault>,
    pub left: String,
}

pub fn run<R>(src: &str, f: impl FnOnce(&mut Host) -> R) -> Run<R> {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let (result, left) = {
        let cur = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        let mut host = Host {
            cur,
            depth: Depth::new(),
            exprs: IdArena::new(),
            statements: IdArena::new(),
            bodies: IdArena::new(),
            functions: IdArena::new(),
        };
        let result = f(&mut host);
        let mut left = vec![];
        while !host.cur.at_endfile() {
            left.push(host.cur.bump().kind.to_string());
        }
        (result, left.join(" "))
    };

    Run {
        result,
        faults,
        left,
    }
}

/// `this`, `&this` or `&mut this` when the signature is a method that takes the receiver.
fn this_parameter_text(signature: &ast::InnerFunctionSignature) -> Option<String> {
    let FunctionKind::Method { this, .. } = &signature.kind else {
        return None;
    };
    if !this.ty.contains(ThisType::HAS_THIS) {
        return None;
    }

    let reference = if this.ty.contains(ThisType::HAS_REF) {
        "&"
    } else {
        ""
    };
    let mutable = if this.ty.contains(ThisType::HAS_MUT) {
        "mut "
    } else {
        ""
    };
    Some(format!("{reference}{mutable}this"))
}

/// The first word of `source` after an optional visibility (`pub`, `pub(crate)`): the keyword an item
/// parser must be called at. Harnesses use it so a truncated source never calls a parser it does not belong to.
pub fn word_after_visibility(source: &str) -> &str {
    let mut rest = source.trim_start();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if rest.starts_with('(') {
            // an unclosed `pub(crate` ends at the first space
            let end = rest.find([')', ' ']).map_or(rest.len(), |at| at + 1);
            rest = &rest[end..];
        }
    }
    rest.trim_start()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("")
}
