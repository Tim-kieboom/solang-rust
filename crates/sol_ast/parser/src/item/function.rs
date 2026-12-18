//! Functions, methods and their pieces (GRAMMAR 2.2, 2.3): visibility, modifiers, generics, parameters.

use ast::{
    BodyId, FaultKind, Function, FunctionKind, Generic, InnerFunctionSignature, Mutable, Parameter,
    Spanned, StatementId, StatementKind, ThisType, TypeModifier, TypeNode, Visibility,
};
use tokenizer::{
    Cursor,
    token::{Ident, TokenKind, internal_type::InternalType, keyword::Keyword, symbol::Symbol},
};
use utils::{collections::array::Arr, span::Span};

use crate::statement::{arrow_body, block, finish_statement};
use crate::{
    Abort, AbortResult, HasCursor, Progress, Report, Scope, StatementHost, cast_starts_at,
    expect_ident, expect_symbol, expected, expression, fault_at, fault_here, is_super,
    is_this_type, list, modifier, recover_item, starts_type, ty,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, ast::Fault>;

/// Where a free function sits. A nested function (inside a body) cannot have a visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FunctionScope {
    File,
    Nested,
}

/// `pub`, `pub(crate)`, `pub(super)`, or nothing (private).
pub(crate) fn visibility(cursor: &mut SourceCursor) -> AbortResult<Visibility> {
    if !cursor.eat(&TokenKind::Keyword(Keyword::Pub)) {
        return Ok(Visibility::Private);
    }

    Ok(visibility_restriction(cursor)?.unwrap_or(Visibility::Pub))
}

/// `(crate)` or `(super)`, after `pub` or `mut`. `None` (nothing consumed) when the `(` is not one of those:
/// it belongs to what comes next (`pub (int, int) a`).
pub(crate) fn visibility_restriction(cursor: &mut SourceCursor) -> AbortResult<Option<Visibility>> {
    let restricted = cursor.at_symbol(Symbol::RoundOpen)
        && match &cursor.nth(1).kind {
            TokenKind::Keyword(Keyword::Crate) => true,
            TokenKind::Ident(ident) => is_super(ident),
            _ => false,
        };
    if !restricted {
        return Ok(None);
    }

    cursor.bump(); // `(`
    let visibility = match cursor.bump().kind {
        TokenKind::Keyword(Keyword::Crate) => Visibility::PubCrate,
        _ => Visibility::PubSuper,
    };
    expect_symbol(cursor, Symbol::RoundClose)?;
    Ok(Some(visibility))
}

/// `[mut | const]`. `mut` is the default for a function and is redundant: it is a warning, not a fault.
pub(crate) fn function_modifier(cursor: &mut SourceCursor) -> TypeModifier {
    let span = cursor.span();
    match modifier(cursor) {
        TypeModifier::Mut => {
            let kind = FaultKind::ExplicitMutInFunction;
            cursor.faults_mut().warning(kind, span);
            TypeModifier::Mut
        }
        TypeModifier::Comptime => TypeModifier::Comptime,
        TypeModifier::Immut => TypeModifier::Mut,
    }
}

/// `<T, U: Display + Clone>`, or nothing when there is no `<`.
pub(crate) fn generics_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<Generic>> {
    if !parser.cursor().at_symbol(Symbol::Lesser) {
        return Ok(vec![]);
    }

    let generics = list(parser, Symbol::Lesser, Symbol::Greater, |parser| {
        let name = expect_ident(parser.cursor())?;
        let bounds = if parser.cursor().eat_symbol(Symbol::Colon) {
            bounds(parser)?
        } else {
            vec![]
        };

        Ok(Generic {
            name,
            bounds: Arr::from_vec(bounds),
            lifetime_bounds: Arr::new(),
        })
    })?;

    if generics.is_empty() {
        return Err(fault_here(
            parser.cursor(),
            FaultKind::EmptyGenericParameters,
        ));
    }

    Ok(generics)
}

/// `A + B + C`
fn bounds<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<TypeNode>> {
    let mut bounds = vec![ty(parser)?];
    while parser.cursor().eat_symbol(Symbol::Add) {
        bounds.push(ty(parser)?);
    }

    Ok(bounds)
}

/// `where T: A + B, U: C` at the current `where`. The bounds are added to the generic of that name.
pub(crate) fn where_clause<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    generics: &mut [Generic],
) -> AbortResult<()> {
    parser.cursor().bump(); // `where`
    loop {
        let name_span = parser.cursor().span();
        let name = expect_ident(parser.cursor())?;
        expect_symbol(parser.cursor(), Symbol::Colon)?;
        let added = bounds(parser)?;

        let Some(generic) = generics
            .iter_mut()
            .find(|generic| generic.name.as_str() == name.as_str())
        else {
            let kind = FaultKind::UnknownGenericParameter(name.as_str().into());
            return Err(fault_at(parser.cursor(), kind, name_span));
        };

        let mut all: Vec<TypeNode> = generic.bounds.iter().cloned().collect();
        all.extend(added);
        generic.bounds = Arr::from_vec(all);

        let cursor = parser.cursor();
        if !cursor.eat_symbol(Symbol::Comma) {
            return Ok(());
        }

        // a trailing comma in front of the body
        if cursor.at_symbol(Symbol::CurlyOpen) || cursor.at_symbol(Symbol::Arrow) {
            return Ok(());
        }
    }
}

enum ParameterItem {
    This(ThisType),
    Parameter(Parameter),
}

/// Whether a parameter list may start with `this`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThisParameter {
    Allowed,
    Forbidden,
}

impl ThisParameter {
    fn allowed_for(is_method: bool) -> Self {
        if is_method {
            Self::Allowed
        } else {
            Self::Forbidden
        }
    }
}

/// `( [this-parameter ,] parameter, ... )`. The `this` parameter is only allowed in a method, and first.
/// Optional parameters (`name type = default`) must follow all required ones.
fn parameters<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    policy: ThisParameter,
) -> AbortResult<(ThisType, Vec<Parameter>)> {
    let mut index = 0usize;
    let mut seen_optional = false;
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let position = index;
        index += 1;

        if let Some(this) = this_parameter(parser.cursor()) {
            if policy == ThisParameter::Forbidden || position != 0 {
                return Err(fault_here(
                    parser.cursor(),
                    FaultKind::ThisNotFirstParameter,
                ));
            }
            return Ok(ParameterItem::This(this));
        }

        let parameter = parameter(parser)?;
        if parameter.default.is_some() {
            seen_optional = true;
        } else if seen_optional {
            let kind = FaultKind::RequiredAfterOptionalParameter;
            let span = parameter.name.span;
            return Err(fault_at(parser.cursor(), kind, span));
        }

        Ok(ParameterItem::Parameter(parameter))
    })?;

    let mut this = ThisType::NONE;
    let mut parameters = vec![];
    for item in items {
        match item {
            ParameterItem::This(flags) => this = flags,
            ParameterItem::Parameter(parameter) => parameters.push(parameter),
        }
    }

    Ok((this, parameters))
}

/// `this`, `&this` or `&mut this`; consumes them and returns the flags, or `None` (nothing consumed).
pub(super) fn this_parameter(cursor: &mut SourceCursor) -> Option<ThisType> {
    let is_this = |kind: &TokenKind| matches!(kind, TokenKind::Keyword(Keyword::This));
    if is_this(cursor.kind()) {
        cursor.bump();
        return Some(ThisType::HAS_THIS);
    }

    if !cursor.at_symbol(Symbol::And) {
        return None;
    }

    if is_this(&cursor.nth(1).kind) {
        cursor.bump();
        cursor.bump();
        return Some(ThisType::HAS_THIS.add(ThisType::HAS_REF));
    }

    let is_mut = matches!(cursor.nth(1).kind, TokenKind::Keyword(Keyword::Mut));
    if is_mut && is_this(&cursor.nth(2).kind) {
        cursor.bump();
        cursor.bump();
        cursor.bump();
        return Some(
            ThisType::HAS_THIS
                .add(ThisType::HAS_REF)
                .add(ThisType::HAS_MUT),
        );
    }

    None
}

/// `name type` or `name type = default`
fn parameter<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Parameter> {
    let name = expect_ident(parser.cursor())?;
    let ty = ty(parser)?;
    let default = if parser.cursor().eat_symbol(Symbol::Assign) {
        Some(expression(parser)?)
    } else {
        None
    };

    Ok(Parameter {
        attributes: Arr::new(),
        mutable: Mutable::Immut,
        name,
        ty,
        default,
    })
}

/// A function that is not a method: `[vis] [mod] name [generics] (params) [type] [where] body`.
pub(crate) fn function<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    scope: FunctionScope,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let has_visibility = parser.cursor().at(&TokenKind::Keyword(Keyword::Pub));
    let visibility = visibility(parser.cursor())?;
    if has_visibility && scope == FunctionScope::Nested {
        // a fault, but the rest still parses (GRAMMAR 4.5)
        let _ = fault_here(
            parser.cursor(),
            FaultKind::VisibilityNotAllowed("a nested function".into()),
        );
    }

    let modifier = function_modifier(parser.cursor());
    let name = expect_ident(parser.cursor())?;
    function_rest(parser, start, visibility, modifier, name, None)
}

/// `[vis] [mod] Type :: name [generics] ([this,] params) [type] [where] body`
pub(crate) fn method<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    let name = expect_ident(parser.cursor())?;
    function_rest(parser, start, visibility, modifier, name, Some(receiver))
}

/// `Type :: { [vis] [mod] name(...) ... }`: every member is a method of `Type`. A member that fails is skipped
/// (recovery per member), the others are kept.
pub(crate) fn method_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    method_block_body(parser, &receiver)
}

/// `{ members }` of a method block, at the `{`; every member is a method of `receiver`. Also the tail of a
/// `struct`, `union` or `enum` (`)::{ ... }`).
pub(crate) fn method_block_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<Vec<StatementId>> {
    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;

    let mut members = vec![];
    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let start_position = cursor.position();
        match method_block_member(parser, receiver) {
            Ok(statement) => members.push(statement),
            Err(Abort) => recover_item(parser.cursor(), Scope::Block, start_position, |_| true),
        }

        progress.ensure(parser.cursor());
    }

    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
    Ok(members)
}

fn method_block_member<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());

    if cast_starts_at(parser.cursor(), 0) {
        return cast_rest(parser, start, visibility, modifier, receiver.clone());
    }

    let name = expect_ident(parser.cursor())?;
    function_rest(
        parser,
        start,
        visibility,
        modifier,
        name,
        Some(receiver.clone()),
    )
}

/// Everything after the name. `receiver` is the type of a method.
fn function_rest<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
    visibility: Visibility,
    modifier: TypeModifier,
    name: Ident,
    receiver: Option<TypeNode>,
) -> AbortResult<StatementId> {
    let mut signature = signature_rest(parser, visibility, modifier, name, receiver)?;
    let body = function_body(parser)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    signature.span = span;
    let function = parser.alloc_function(Function::new(signature, body));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Function(function), span)))
}

/// `{ ... }` or `=> expression`.
fn function_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<BodyId> {
    if parser.cursor().at_symbol(Symbol::CurlyOpen) {
        block(parser)
    } else if parser.cursor().at_symbol(Symbol::Arrow) {
        arrow_body(parser)
    } else {
        Err(fault_here(parser.cursor(), FaultKind::ExpectedFunctionBody))
    }
}

/// `[vis] [mod] Type :: This . ( [name type] ) body`: a cast definition at the top level of a file.
pub(crate) fn cast_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    cast_rest(parser, start, visibility, modifier, receiver)
}

/// At `This`: `This . ( [name type] ) body`. Also a member of a method block, where `receiver` is implied.
fn cast_rest<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
    visibility: Visibility,
    modifier: TypeModifier,
    receiver: TypeNode,
) -> AbortResult<StatementId> {
    let TokenKind::Ident(name) = parser.cursor().kind().clone() else {
        return Err(expected(parser.cursor(), "`This`"));
    };
    if !is_this_type(&TokenKind::Ident(name.clone())) {
        return Err(expected(parser.cursor(), "`This`"));
    }
    parser.cursor().bump();

    expect_symbol(parser.cursor(), Symbol::Dot)?;
    let (_, parameters) = parameters(parser, ThisParameter::Forbidden)?;
    if let Some(extra) = parameters.get(1) {
        let kind = FaultKind::CastParameterCount;
        let span = extra.name.span;
        return Err(fault_at(parser.cursor(), kind, span));
    }

    let body = function_body(parser)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    let signature = InnerFunctionSignature {
        span,
        attributes: Arr::new(),
        lifetimes: Arr::new(),
        name,
        kind: FunctionKind::Cast {
            ty: receiver.clone(),
        },
        modifier,
        generics: Arr::from_vec(vec![]),
        parameters: Arr::from_vec(parameters),
        return_type: receiver,
        visibility,
    };

    let function = parser.alloc_function(Function::new(signature, body));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Function(function), span)))
}

/// `[<generics>] ( parameters ) [return type] [where ...]`, after the name. The span is not set yet (it
/// ends after the body, which the caller parses).
pub(crate) fn signature_rest<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    visibility: Visibility,
    modifier: TypeModifier,
    name: Ident,
    receiver: Option<TypeNode>,
) -> AbortResult<InnerFunctionSignature> {
    let start = name.span;
    let mut generics = generics_definition(parser)?;
    let (this, parameters) = parameters(parser, ThisParameter::allowed_for(receiver.is_some()))?;

    let cursor = parser.cursor();
    let has_return_type = !cursor.endline_before() && starts_type(cursor.kind());
    let return_type = if has_return_type {
        ty(parser)?
    } else {
        TypeNode::Internal(InternalType::None)
    };

    if parser.cursor().at(&TokenKind::Keyword(Keyword::Where)) {
        where_clause(parser, &mut generics)?;
    }

    let kind = match receiver {
        Some(ty) => FunctionKind::Method {
            ty,
            this,
            this_lifetime: None,
        },
        None => FunctionKind::Normal,
    };

    Ok(InnerFunctionSignature {
        span: start,
        attributes: Arr::new(),
        lifetimes: Arr::new(),
        name,
        kind,
        modifier,
        generics: Arr::from_vec(generics),
        parameters: Arr::from_vec(parameters),
        return_type,
        visibility,
    })
}

/// The span from `start` to the end of the last consumed token.
pub(crate) fn span_since<'source, 'sinks, P: HasCursor<'source, 'sinks>>(
    parser: &mut P,
    start: Span,
) -> Span {
    match parser.cursor().prev_span() {
        Some(end) => start.combine(end),
        None => start,
    }
}
