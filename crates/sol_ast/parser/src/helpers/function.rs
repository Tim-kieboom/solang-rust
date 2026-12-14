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

use super::statement::{arrow_body, block, finish_statement};
use crate::{
    Abort, AbortResult, HasCursor, Progress, Report, Scope, StatementHost, expect_ident,
    expect_symbol, expected, expression, fault_here, list, modifier, recover_item, starts_type, ty,
};

type SourceCursor<'source, 'sinks> = Cursor<'source, 'sinks, ast::Fault>;

/// Where a free function sits. A nested function (inside a body) cannot have a visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionScope {
    File,
    Nested,
}

/// `pub`, `pub(crate)`, `pub(super)`, or nothing (private).
pub fn visibility(cursor: &mut SourceCursor) -> AbortResult<Visibility> {
    if !cursor.eat(&TokenKind::Keyword(Keyword::Pub)) {
        return Ok(Visibility::Private);
    }

    Ok(visibility_restriction(cursor)?.unwrap_or(Visibility::Pub))
}

/// `(crate)` or `(super)`, after `pub` or `mut`. `None` (nothing consumed) when the `(` is not one of those:
/// it belongs to what comes next (`pub (int, int) a`).
pub fn visibility_restriction(cursor: &mut SourceCursor) -> AbortResult<Option<Visibility>> {
    let restricted = cursor.at_symbol(Symbol::RoundOpen)
        && match &cursor.nth(1).kind {
            TokenKind::Keyword(Keyword::Crate) => true,
            TokenKind::Ident(ident) => ident.as_str() == "super",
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
pub fn function_modifier(cursor: &mut SourceCursor) -> TypeModifier {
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
pub fn generics_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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
pub fn where_clause<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    generics: &mut Vec<Generic>,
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
            return Err(parser.cursor().faults_mut().error(kind, name_span));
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

/// `( [this-parameter ,] parameter, ... )`. The `this` parameter is only allowed in a method, and first.
/// Optional parameters (`name type = default`) must follow all required ones.
pub fn parameters<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    allow_this: bool,
) -> AbortResult<(ThisType, Vec<Parameter>)> {
    let mut index = 0usize;
    let mut seen_optional = false;
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let position = index;
        index += 1;

        if let Some(this) = this_parameter(parser.cursor()) {
            if !allow_this || position != 0 {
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
            return Err(parser.cursor().faults_mut().error(kind, span));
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
fn this_parameter(cursor: &mut SourceCursor) -> Option<ThisType> {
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
        mutable: Mutable::Immut,
        name,
        ty,
        default,
    })
}

/// A function that is not a method: `[vis] [mod] name [generics] (params) [type] [where] body`.
pub fn function<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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
pub fn method<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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
pub fn method_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<StatementId>> {
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    method_block_body(parser, &receiver)
}

/// `{ members }` of a method block, at the `{`; every member is a method of `receiver`. Also the tail of a
/// `struct`, `union` or `enum` (`)::{ ... }`).
pub fn method_block_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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

    let is_cast = matches!(&parser.cursor().kind(), TokenKind::Ident(ident) if ident.as_str() == "This")
        && matches!(parser.cursor().nth(1).kind, TokenKind::Symbol(Symbol::Dot));
    if is_cast {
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
pub fn cast_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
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
    let name = match parser.cursor().kind().clone() {
        TokenKind::Ident(name) if name.as_str() == "This" => {
            parser.cursor().bump();
            name
        }
        _ => return Err(expected(parser.cursor(), "`This`")),
    };

    expect_symbol(parser.cursor(), Symbol::Dot)?;
    let (_, parameters) = parameters(parser, false)?;
    if let Some(extra) = parameters.get(1) {
        let kind = FaultKind::CastParameterCount;
        let span = extra.name.span;
        return Err(parser.cursor().faults_mut().error(kind, span));
    }

    let body = function_body(parser)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    let signature = InnerFunctionSignature {
        span,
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
    let (this, parameters) = parameters(parser, receiver.is_some())?;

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
        Some(ty) => FunctionKind::Method { ty, this },
        None => FunctionKind::Normal,
    };

    Ok(InnerFunctionSignature {
        span: start,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasCursor;
    use crate::helpers::testing::{Run, run};
    use utils::fault::FaultMode;

    struct Outcome {
        shown: String,
        faults: Vec<(FaultMode, String)>,
        left: String,
    }

    fn outcome(
        source: &str,
        parse: impl FnOnce(&mut crate::helpers::testing::Host) -> AbortResult<Vec<StatementId>>,
    ) -> Outcome {
        let Run {
            result,
            faults,
            left,
        } = run(source, |parser| {
            parse(parser).map(|ids| {
                ids.iter()
                    .map(|id| parser.show_statement(*id))
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
        });
        Outcome {
            shown: result.unwrap_or_else(|_| "<abort>".to_string()),
            faults: faults
                .iter()
                .map(|fault| (fault.mode, fault.kind.to_string()))
                .collect(),
            left,
        }
    }

    fn parse_function(source: &str) -> Outcome {
        outcome(source, |parser| {
            function(parser, FunctionScope::File).map(|id| vec![id])
        })
    }

    fn parse_method(source: &str) -> Outcome {
        outcome(source, |parser| method(parser).map(|id| vec![id]))
    }

    fn ok_function(source: &str) -> String {
        let result = parse_function(source);
        assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
        assert_eq!(result.left, "", "{source}");
        result.shown
    }

    fn ok_method(source: &str) -> String {
        let result = parse_method(source);
        assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
        assert_eq!(result.left, "", "{source}");
        result.shown
    }

    fn ok_cast(source: &str) -> String {
        let result = outcome(source, |parser| cast_definition(parser).map(|id| vec![id]));
        assert!(result.faults.is_empty(), "{source}: {:?}", result.faults);
        assert_eq!(result.left, "", "{source}");
        result.shown
    }

    fn fails_function(source: &str, needle: &str) {
        let result = parse_function(source);
        assert_eq!(result.shown, "<abort>", "{source}");
        assert_eq!(result.faults.len(), 1, "{source}: {:?}", result.faults);
        assert!(
            result.faults[0].1.contains(needle),
            "{source}: {:?}",
            result.faults
        );
    }

    #[test]
    fn plain_functions() {
        assert_eq!(
            ok_function("add(a int, b int) int { a + b }"),
            "(fn mut add(a:int, b:int) int {(expr (+ a b))})"
        );
        assert_eq!(
            ok_function("add(a int, b int) int => a + b"),
            "(fn mut add(a:int, b:int) int {(expr (+ a b))})"
        );
        assert_eq!(ok_function("add() {}"), "(fn mut add() none {})");
        assert_eq!(ok_function("add() => 1"), "(fn mut add() none {(expr 1)})");
        assert_eq!(
            ok_function("add(a int,) => 1"),
            "(fn mut add(a:int) none {(expr 1)})"
        );
        assert_eq!(
            ok_function("add(\n a int,\n b &mut int,\n) int => a"),
            "(fn mut add(a:int, b:&mut int) int {(expr a)})"
        );
    }

    #[test]
    fn visibility_and_modifiers() {
        assert_eq!(
            ok_function("const add(a int) int => a"),
            "(fn const add(a:int) int {(expr a)})"
        );
        assert_eq!(ok_function("pub add() {}"), "(fn pub mut add() none {})");
        assert_eq!(
            ok_function("pub(crate) add() {}"),
            "(fn pub(crate) mut add() none {})"
        );
        assert_eq!(
            ok_function("pub(super) add() {}"),
            "(fn pub(super) mut add() none {})"
        );
        assert_eq!(
            ok_function("pub(crate) const add(a int, b int) int => a + b"),
            "(fn pub(crate) const add(a:int, b:int) int {(expr (+ a b))})"
        );
    }

    #[test]
    fn mut_on_a_function_is_a_warning_not_a_fault() {
        let result = parse_function("mut add(a int) int => a");
        assert_eq!(result.shown, "(fn mut add(a:int) int {(expr a)})");
        assert_eq!(result.faults.len(), 1);
        assert_eq!(result.faults[0].0, FaultMode::Warning);
        assert!(result.faults[0].1.contains("not needed"));
        assert_eq!(result.left, "");
    }

    #[test]
    fn generics_and_bounds() {
        assert_eq!(
            ok_function("add<T>(a T) T => a"),
            "(fn mut add<T>(a:T) T {(expr a)})"
        );
        assert_eq!(
            ok_function("add<T, U>(a T, b U) => a"),
            "(fn mut add<T,U>(a:T, b:U) none {(expr a)})"
        );
        assert_eq!(
            ok_function("add<T: Display + Clone>(a T) T => a"),
            "(fn mut add<T:Display+Clone>(a:T) T {(expr a)})"
        );
        assert_eq!(
            ok_function("add<T: List<int>>(a T) => a"),
            "(fn mut add<T:List<int>>(a:T) none {(expr a)})"
        );
    }

    #[test]
    fn where_clauses_add_bounds_to_the_generic() {
        assert_eq!(
            ok_function("add<T>(a T) T where T: Display => a"),
            "(fn mut add<T:Display>(a:T) T {(expr a)})"
        );
        assert_eq!(
            ok_function("add<T: Clone>(a T) T where T: Display + Debug { a }"),
            "(fn mut add<T:Clone+Display+Debug>(a:T) T {(expr a)})"
        );
        assert_eq!(
            ok_function("add<T, U>(a T, b U) where T: A, U: B { }"),
            "(fn mut add<T:A,U:B>(a:T, b:U) none {})"
        );
        assert_eq!(
            ok_function("add<T>(a T) where T: A, { }"),
            "(fn mut add<T:A>(a:T) none {})"
        );
        fails_function(
            "add<T>(a T) where U: Display => a",
            "not a generic parameter",
        );
        fails_function(
            "add(a int) where T: Display => a",
            "not a generic parameter",
        );
    }

    #[test]
    fn optional_parameters() {
        assert_eq!(
            ok_function("greet(name str, loud bool = false) { }"),
            "(fn mut greet(name:str, loud:bool=false) none {})"
        );
        assert_eq!(
            ok_function("scale(v int, by int = 2) int => v * by"),
            "(fn mut scale(v:int, by:int=2) int {(expr (* v by))})"
        );

        // the bad parameter is skipped and reported, the function itself still parses
        let result = parse_function("add(a int, b int = 1, c int) int => a");
        assert_eq!(result.shown, "(fn mut add(a:int, b:int=1) int {(expr a)})");
        assert_eq!(result.faults.len(), 1);
        assert!(result.faults[0].1.contains("required parameter"));
    }

    #[test]
    fn function_errors() {
        fails_function("add(a int) int", "function body");
        fails_function("add a int => 1", "expected");
        fails_function("add(a int", "expected");
        fails_function("add<>(a int) => 1", "generic");
    }

    #[test]
    fn a_bad_parameter_is_skipped_and_the_function_still_parses() {
        // `a` and `b` have no type: two faults, the function is returned without them
        let result = parse_function("add(a, b) int => a");
        assert_eq!(result.shown, "(fn mut add() int {(expr a)})");
        assert_eq!(result.faults.len(), 2);
        assert!(
            result
                .faults
                .iter()
                .all(|(_, message)| message.contains("expected type"))
        );

        // `this` outside a method
        let result = parse_function("add(this, a int) => 1");
        assert_eq!(result.shown, "(fn mut add(a:int) none {(expr 1)})");
        assert_eq!(result.faults.len(), 1);
        assert!(
            result.faults[0]
                .1
                .contains("only allowed as the first parameter of a method")
        );

        let result = parse_function("add(a int, &this) => 1");
        assert_eq!(result.shown, "(fn mut add(a:int) none {(expr 1)})");
        assert_eq!(result.faults.len(), 1);
    }

    #[test]
    fn a_return_type_must_be_on_the_same_line() {
        // the next line is the next statement, here the missing body is the fault
        fails_function("add()\nint => 1", "function body");
    }

    #[test]
    fn methods() {
        assert_eq!(
            ok_method("u8::max() u8 => 255"),
            "(fn mut u8::max() u8 {(expr 255)})"
        );
        assert_eq!(
            ok_method("Data::value(&this) int => 1"),
            "(fn mut Data::value(&this) int {(expr 1)})"
        );
        assert_eq!(
            ok_method("Data::set(&mut this, v int) { }"),
            "(fn mut Data::set(&mut this, v:int) none {})"
        );
        assert_eq!(
            ok_method("Data::consume(this) => 1"),
            "(fn mut Data::consume(this) none {(expr 1)})"
        );
        assert_eq!(
            ok_method("List<int>::len(&this) int => 1"),
            "(fn mut List<int>::len(&this) int {(expr 1)})"
        );
        assert_eq!(
            ok_method("pub const Data::make<T>(v T) Data => 1"),
            "(fn pub const Data::make<T>(v:T) Data {(expr 1)})"
        );
    }

    #[test]
    fn this_must_be_the_first_parameter_of_a_method() {
        let result = parse_method("Data::f(a int, this) {}");
        assert_eq!(result.shown, "(fn mut Data::f(a:int) none {})");
        assert_eq!(result.faults.len(), 1);
        assert!(result.faults[0].1.contains("first parameter"));
    }

    #[test]
    fn method_blocks() {
        let result = outcome(
            "Data::{\n value(&this) int => 1\n set(&mut this, v int) { }\n}",
            |parser| method_block(parser),
        );
        assert!(result.faults.is_empty(), "{:?}", result.faults);
        assert_eq!(
            result.shown,
            "(fn mut Data::value(&this) int {(expr 1)}) | (fn mut Data::set(&mut this, v:int) none {})"
        );
        assert_eq!(result.left, "");

        let result = outcome("Data::{ a() {}; b() {} }", |parser| method_block(parser));
        assert!(result.faults.is_empty(), "{:?}", result.faults);
        assert_eq!(
            result.shown,
            "(fn mut Data::a() none {}) | (fn mut Data::b() none {})"
        );

        let result = outcome("Data::{ }", |parser| method_block(parser));
        assert!(result.faults.is_empty());
        assert_eq!(result.shown, "");

        let result = outcome("Data::{ pub const a() => 1 }", |parser| {
            method_block(parser)
        });
        assert_eq!(result.shown, "(fn pub const Data::a() none {(expr 1)})");
    }

    #[test]
    fn a_bad_member_does_not_lose_the_others() {
        let result = outcome("Data::{ a() {}\n 1\n b() {} }", |parser| {
            method_block(parser)
        });
        assert_eq!(result.faults.len(), 1, "{:?}", result.faults);
        assert_eq!(
            result.shown,
            "(fn mut Data::a() none {}) | (fn mut Data::b() none {})"
        );
        assert_eq!(result.left, "");
    }

    #[test]
    fn casts() {
        assert_eq!(
            ok_cast("Data::This.(name str) => 1"),
            "(fn mut Data::This(name:str) Data {(expr 1)})"
        );
        assert_eq!(
            ok_cast("Data::This.() => 1"),
            "(fn mut Data::This() Data {(expr 1)})"
        );
        assert_eq!(
            ok_cast("pub const Data::This.(x int) { 1 }"),
            "(fn pub const Data::This(x:int) Data {(expr 1)})"
        );
        assert_eq!(
            ok_cast("List<int>::This.(x int) => 1"),
            "(fn mut List<int>::This(x:int) List<int> {(expr 1)})"
        );
        assert_eq!(
            ok_cast("u8::This.(c char) => 1"),
            "(fn mut u8::This(c:char) u8 {(expr 1)})"
        );
    }

    #[test]
    fn cast_errors() {
        let fails = |source: &str, needle: &str| {
            let result = outcome(source, |parser| cast_definition(parser).map(|id| vec![id]));
            assert_eq!(result.shown, "<abort>", "{source}");
            assert!(
                result
                    .faults
                    .iter()
                    .any(|(_, message)| message.contains(needle)),
                "{source}: {:?}",
                result.faults
            );
        };

        // exactly one parameter
        fails("Data::This.(a int, b int) => 1", "one parameter");
        fails("Data::This.(a int)", "function body");
        fails("Data::That.(a int) => 1", "`This`");
        fails("Data::This(a int) => 1", "expected");
        fails("Data::This.(a int", "expected");
    }

    #[test]
    fn a_bad_cast_parameter_is_skipped_like_any_other() {
        let result = outcome("Data::This.(a) => 1", |parser| {
            cast_definition(parser).map(|id| vec![id])
        });
        assert_eq!(result.shown, "(fn mut Data::This() Data {(expr 1)})");
        assert_eq!(result.faults.len(), 1, "{:?}", result.faults);
    }

    #[test]
    fn a_cast_in_a_method_block_has_the_block_type_as_receiver() {
        let result = outcome(
            "Data::{\n This.(name str) => 1\n This.() => 2\n value(&this) int => 3\n}",
            |parser| method_block(parser),
        );
        assert!(result.faults.is_empty(), "{:?}", result.faults);
        assert_eq!(
            result.shown,
            "(fn mut Data::This(name:str) Data {(expr 1)}) | (fn mut Data::This() Data {(expr 2)}) | (fn mut Data::value(&this) int {(expr 3)})"
        );

        let result = outcome("Data::{ This.(a int, b int) => 1\n a() {} }", |parser| {
            method_block(parser)
        });
        assert_eq!(result.faults.len(), 1, "{:?}", result.faults);
        assert_eq!(result.shown, "(fn mut Data::a() none {})");
    }

    #[test]
    fn an_unclosed_method_block_is_one_fault() {
        let result = outcome("Data::{ a() {}", |parser| method_block(parser));
        assert_eq!(result.shown, "<abort>");
        assert_eq!(result.faults.len(), 1);
    }

    #[test]
    fn visibility_forms() {
        let parse = |source: &str| {
            let Run {
                result,
                left,
                faults,
            } = run(source, |parser| visibility(parser.cursor()));
            (result, left, faults.len())
        };

        assert_eq!(parse("a"), (Ok(Visibility::Private), "a".to_string(), 0));
        assert_eq!(parse("pub a"), (Ok(Visibility::Pub), "a".to_string(), 0));
        assert_eq!(
            parse("pub(crate) a"),
            (Ok(Visibility::PubCrate), "a".to_string(), 0)
        );
        assert_eq!(
            parse("pub(super) a"),
            (Ok(Visibility::PubSuper), "a".to_string(), 0)
        );
        assert_eq!(
            parse("pub ( crate ) a"),
            (Ok(Visibility::PubCrate), "a".to_string(), 0)
        );
        // a `(` that is not a restriction belongs to what follows
        assert_eq!(
            parse("pub (int, int) a"),
            (Ok(Visibility::Pub), "( int , int ) a".to_string(), 0)
        );
        assert!(parse("pub(crate a").0.is_err());
    }

    #[test]
    fn this_parameter_forms() {
        let parse = |source: &str| run(source, |parser| this_parameter(parser.cursor())).result;

        assert_eq!(parse("this"), Some(ThisType::HAS_THIS));
        assert_eq!(
            parse("&this"),
            Some(ThisType::HAS_THIS.add(ThisType::HAS_REF))
        );
        assert_eq!(
            parse("&mut this"),
            Some(
                ThisType::HAS_THIS
                    .add(ThisType::HAS_REF)
                    .add(ThisType::HAS_MUT)
            )
        );
        assert_eq!(parse("a"), None);
        assert_eq!(parse("&a"), None);
        assert_eq!(parse("&mut a"), None);

        // a failed match consumes nothing
        let Run { left, .. } = run("&mut a", |parser| this_parameter(parser.cursor()));
        assert_eq!(left, "& mut a");
    }

    #[test]
    fn every_prefix_of_a_function_terminates() {
        let source = "pub(crate) const add<T: A + B, U>(a T, b &mut U = 1) List<int> where T: C { x := 1\n return a }";
        for end in 0..=source.len() {
            let _ = run(&source[..end], |parser| {
                function(parser, FunctionScope::File).is_ok()
            });
            let _ = run(&source[..end], |parser| method_block(parser).is_ok());
        }
    }
}
