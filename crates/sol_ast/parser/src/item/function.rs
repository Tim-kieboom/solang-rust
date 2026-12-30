//! Functions, methods and their pieces (GRAMMAR 2.2, 2.3): visibility, modifiers, generics, parameters.

use crate::support::recover_statement;
use ast::{
    Asyncness, BodyId, Contract, ContractKind, Function, FunctionKind, GenericType,
    InnerFunctionSignature, Lifetime, LifetimeParameter, Mutable, Parameter, ParameterThis, Safety,
    Spanned, StatementId, StatementKind, ThisType, TypeModifier, TypeNode, TypeNodeKind,
    Visibility,
};
use tokenizer::token::{
    Ident, TokenKind, internal_type::InternalType, keyword::Keyword, symbol::Symbol,
};
use utils::{collections::array::Arr, span::Span};

use crate::{
    AbortResult, FaultKind, Progress, Report, Scope, StatementHost, cast_starts_at, expect_ident,
    expect_symbol, expected, expression, fault_at, fault_here, is_this_type, list, modifier,
    starts_type, try_lifetime, ty,
};
use crate::{
    FaultCursor,
    statement::{arrow_body, block, finish_statement},
};

use super::declaration::{Owner, at_member_type, member_type};
pub(crate) use super::function_helpers::*;
use super::implementation::impl_definition;
use crate::{Place, leading_attributes, report_unplaced};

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
    let safety = function_safety(parser.cursor());
    let asyncness =
        Asyncness::from_keyword(parser.cursor().eat(&TokenKind::Keyword(Keyword::Async)));
    let name = expect_ident(parser.cursor())?;
    let head = Head::new(start, visibility, modifier, safety, asyncness);
    function_rest(parser, head, name, None)
}

/// `[vis] [mod] Type :: name [generics] ([this,] params) [type] [where] body`
pub(crate) fn method<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    let modifier = function_modifier(parser.cursor());
    let safety = function_safety(parser.cursor());
    let asyncness =
        Asyncness::from_keyword(parser.cursor().eat(&TokenKind::Keyword(Keyword::Async)));
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    let name = expect_ident(parser.cursor())?;
    let head = Head::new(start, visibility, modifier, safety, asyncness);
    function_rest(parser, head, name, Some(receiver))
}

/// `Type :: { [vis] [mod] name(...) ... }`: every member is a method of `Type`. A member that fails is skipped
/// (recovery per member), the others are kept.
pub(crate) fn method_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    method_block_body(parser, &receiver, None, statements)
}

/// `<T: A, const N uint> [N]T::impl Trait ..`: impls of a head that declares none of its parameters itself
/// (GRAMMAR 2.3), and method blocks of such a head.
pub(crate) fn generic_block<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let generics = generics_definition(parser)?;
    let receiver = ty(parser)?;
    expect_symbol(parser.cursor(), Symbol::ColonColon)?;
    let first = statements.len();
    method_block_body(parser, &receiver, None, statements)?;
    let mut others = false;
    for &member in &statements[first..] {
        others |= !parser.declare_generics(member, &generics);
    }
    if others {
        let what = "a method or an `impl` after generic parameters in front of a type";
        return Err(expected(parser.cursor(), what));
    }
    Ok(())
}

/// `Type::impl Trait ..`: a block of exactly one impl, no braces around it.
fn single_impl<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    statements.push(impl_definition(parser, receiver)?);
    Ok(())
}

/// `[where_clause] { members }` of a method block, after the `::`; every member is a method of `receiver`.
/// Also the tail of a `struct`, `union` or `enum` (`)::{ ... }`).
pub(crate) fn method_block_body<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
    declaring: Option<&Owner>,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    if parser.cursor().at(&TokenKind::Keyword(Keyword::Impl)) {
        return single_impl(parser, receiver, statements);
    }

    let mut head_bounds = Vec::new();
    if parser.cursor().at(&TokenKind::Keyword(Keyword::Where)) {
        head_bounds = crate::item::implementation::head_parameters(receiver);
        // what lifetimes outlive is for the borrow checker, which does not read it of a block yet
        where_clause(parser, &mut head_bounds, None)?;
        head_bounds.retain(|it| !it.bounds.is_empty() || !it.lifetime_bounds.is_empty());
    }
    let first = statements.len();

    expect_symbol(parser.cursor(), Symbol::CurlyOpen)?;

    let mut progress = Progress::new(parser.cursor());
    loop {
        let cursor = parser.cursor();
        if cursor.at_endfile() || cursor.at_symbol(Symbol::CurlyClose) {
            break;
        }

        let start_position = cursor.position();
        if block_entry(parser, receiver, declaring, statements).is_err() {
            recover_statement(parser.cursor(), Scope::Block, start_position);
        }

        progress.ensure(parser.cursor());
    }

    expect_symbol(parser.cursor(), Symbol::CurlyClose)?;
    if !head_bounds.is_empty() {
        for &member in &statements[first..] {
            parser.bound_head(member, &head_bounds);
        }
    }
    Ok(())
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
        TypeNodeKind::Internal(InternalType::None).at(name.span)
    };

    let mut this_bounds = Vec::new();
    let mut lifetimes = Vec::new();
    if parser.cursor().at(&TokenKind::Keyword(Keyword::Where)) {
        // only a method has a `This` to bound
        let this = receiver.is_some().then_some(&mut this_bounds);
        lifetimes = where_clause(parser, &mut generics, this)?;
    }

    let contracts = contracts(parser)?;
    let kind = match receiver {
        Some(ty) => FunctionKind::Method { ty, this },
        None => FunctionKind::Normal,
    };

    Ok(InnerFunctionSignature {
        span: start,
        head: start,
        attributes: Arr::new(),
        lifetimes: Arr::from_vec(lifetimes),
        name,
        kind,
        modifier,
        asyncness: Asyncness::Sync,
        safety: Safety::Safe,
        generics: Arr::from_vec(generics),
        parameters: Arr::from_vec(parameters),
        return_type,
        this_bounds: Arr::from_vec(this_bounds),
        head_bounds: Arr::new(),
        block_generics: Arr::new(),
        constant: false,
        contracts: Arr::from_vec(contracts),
        visibility,
    })
}

/// `requires cond`, `requires.debug cond` and `ensures cond`, one clause after the other (GRAMMAR 10.2). The
/// words are contextual: a clause starts with one of them followed by neither `(` nor `:`.
fn contracts<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<Contract>> {
    let mut all = vec![];
    while let Some(kind) = contract_start(parser.cursor()) {
        parser.cursor().bump();
        if kind == ContractKind::RequiresDebug {
            parser.cursor().bump_symbol(Symbol::Dot);
            parser.cursor().bump(); // `debug`
        }

        let condition = parser.with_place(Place::Contract, expression)?;
        all.push(Contract { kind, condition });
    }

    Ok(all)
}

/// The kind of the clause that starts at the cursor, if one does.
fn contract_start(cursor: &mut FaultCursor) -> Option<ContractKind> {
    let TokenKind::Ident(name) = cursor.kind().clone() else {
        return None;
    };

    let kind = match name.as_str() {
        "requires" => ContractKind::Requires,
        "ensures" => ContractKind::Ensures,
        _ => return None,
    };

    let next = cursor.nth(1).kind.clone();
    if kind == ContractKind::Requires
        && next == TokenKind::Symbol(Symbol::Dot)
        && matches!(&cursor.nth(2).kind, TokenKind::Ident(word) if word.as_str() == "debug")
    {
        return Some(ContractKind::RequiresDebug);
    }

    let is_call_or_label = matches!(
        next,
        TokenKind::Symbol(Symbol::RoundOpen | Symbol::Colon | Symbol::Declare | Symbol::Assign)
    );
    (!is_call_or_label).then_some(kind)
}

/// `(crate)` or `(this)`, after `pub` or `mut`. `None` (nothing consumed) when the `(` is not one of those:
/// it belongs to what comes next (`pub (int, int) a`).
pub(crate) fn visibility_restriction(cursor: &mut FaultCursor) -> AbortResult<Option<Visibility>> {
    let restricted = cursor.at_symbol(Symbol::RoundOpen)
        && matches!(
            &cursor.nth(1).kind,
            TokenKind::Keyword(Keyword::Crate | Keyword::This)
        );
    if !restricted {
        return Ok(None);
    }

    cursor.bump_symbol(Symbol::RoundOpen);
    let visibility = match cursor.bump().kind {
        TokenKind::Keyword(Keyword::Crate) => Visibility::PubCrate,
        TokenKind::Keyword(Keyword::This) => Visibility::PubThis,
        _ => Visibility::PubThis,
    };
    expect_symbol(cursor, Symbol::RoundClose)?;
    Ok(Some(visibility))
}

/// `[mut | const]`. A function has no `mut` modifier (O118): it is a fault, and the function still parses.
pub(crate) fn function_modifier(cursor: &mut FaultCursor) -> TypeModifier {
    let span = cursor.span();
    match modifier(cursor) {
        TypeModifier::Mut => {
            let _ = cursor.faults_mut().error(FaultKind::MutOnFunction, span);
            TypeModifier::Mut
        }
        TypeModifier::Comptime => TypeModifier::Comptime,
        TypeModifier::Immut => TypeModifier::Mut,
    }
}

/// `unsafe` in front of a function (GRAMMAR 2.2).
pub(crate) fn function_safety(cursor: &mut FaultCursor) -> Safety {
    if cursor.eat(&TokenKind::Keyword(Keyword::Unsafe)) {
        Safety::Unsafe
    } else {
        Safety::Safe
    }
}

/// `<T, U: Display + Clone>`, or nothing when there is no `<`.
pub(crate) fn generics_definition<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Vec<GenericType>> {
    if !parser.cursor().at_symbol(Symbol::Lesser) {
        return Ok(vec![]);
    }

    let opening = parser.cursor().span();
    let generics = list(parser, Symbol::Lesser, Symbol::Greater, |parser| {
        if let Some(lifetime) = try_lifetime(parser.cursor()) {
            let span = lifetime.name.span;
            return Err(fault_at(
                parser.cursor(),
                FaultKind::LifetimeInGenerics,
                span,
            ));
        }

        if parser.cursor().eat(&TokenKind::Keyword(Keyword::Const)) {
            let name = expect_ident(parser.cursor())?;
            return Ok(GenericType {
                name,
                constant: Some(ty(parser)?),
                bounds: Arr::new(),
                lifetime_bounds: Arr::new(),
                default: None,
            });
        }

        let name = expect_ident(parser.cursor())?;
        let (bounds, lifetime_bounds) = if parser.cursor().eat_symbol(Symbol::Colon) {
            bounds(parser)?
        } else {
            (vec![], vec![])
        };

        let default = if parser.cursor().eat_symbol(Symbol::Assign) {
            Some(ty(parser)?)
        } else {
            None
        };

        Ok(GenericType {
            name,
            constant: None,
            bounds: Arr::from(bounds),
            lifetime_bounds: Arr::from(lifetime_bounds),
            default,
        })
    })?;

    if generics.is_empty() {
        let span = opening.combine(parser.cursor().prev_span().unwrap_or(opening));
        return Err(fault_at(
            parser.cursor(),
            FaultKind::EmptyGenericParameters,
            span,
        ));
    }

    Ok(generics)
}

/// `where T: A + B, 'b: 'a` at the current `where`. The bounds are added to the generic of that name, those of
/// `This` to `this`, which is there in a method; what lifetimes outlive is returned.
pub(crate) fn where_clause<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    generics: &mut [GenericType],
    mut this: Option<&mut Vec<TypeNode>>,
) -> AbortResult<Vec<LifetimeParameter>> {
    parser.cursor().bump_keyword(Keyword::Where);
    let mut outlives = Vec::new();
    loop {
        if let Some(lifetime) = try_lifetime(parser.cursor()) {
            expect_symbol(parser.cursor(), Symbol::Colon)?;
            let (types, lifetimes) = bounds(parser)?;
            if !types.is_empty() {
                return Err(fault_here(parser.cursor(), FaultKind::ExpectedLifetime));
            }
            outlives.push(LifetimeParameter {
                lifetime,
                outlives: Arr::from_vec(lifetimes),
            });
            if !next_where_bound(parser) {
                return Ok(outlives);
            }
            continue;
        }

        let name_span = parser.cursor().span();
        let name = expect_ident(parser.cursor())?;
        expect_symbol(parser.cursor(), Symbol::Colon)?;
        let (new_generics, new_lifetimes) = bounds(parser)?;

        match this.as_deref_mut() {
            Some(this) if is_this_type(&TokenKind::Ident(name.clone())) => {
                this.extend(new_generics)
            }
            _ => {
                let Some(generic) = generics
                    .iter_mut()
                    .find(|generic| generic.name.as_str() == name.as_str())
                else {
                    let kind = FaultKind::UnknownGenericParameter(name.as_str().into());
                    return Err(fault_at(parser.cursor(), kind, name_span));
                };

                if !new_generics.is_empty() {
                    let mut all_generics: Vec<TypeNode> = generic.bounds.iter().cloned().collect();
                    all_generics.extend(new_generics);
                    generic.bounds = Arr::from_vec(all_generics);
                }

                if !new_lifetimes.is_empty() {
                    let mut all_lifetimes: Vec<Lifetime> =
                        generic.lifetime_bounds.iter().cloned().collect();
                    all_lifetimes.extend(new_lifetimes);
                    generic.lifetime_bounds = Arr::from_vec(all_lifetimes);
                }
            }
        }

        if !next_where_bound(parser) {
            return Ok(outlives);
        }
    }
}

/// Eats the comma after a bound of a `where`; `false` when the clause ends there.
fn next_where_bound<'source, 'sinks, P: StatementHost<'source, 'sinks>>(parser: &mut P) -> bool {
    let cursor = parser.cursor();
    // a trailing comma may stand in front of the body
    cursor.eat_symbol(Symbol::Comma)
        && !cursor.at_symbol(Symbol::CurlyOpen)
        && !cursor.at_symbol(Symbol::Arrow)
}

/// `this`, `mut this`, `&this` or `&mut this`; consumes them and returns the flags, or `None` (nothing consumed).
pub(super) fn this_parameter(cursor: &mut FaultCursor) -> Option<ParameterThis> {
    /// What a token can be in `&'a mut this`.
    #[derive(Clone, Copy)]
    enum Part {
        Other,
        Ref,
        This,
        Mut,
        Lifetime,
    }
    use Part::{Lifetime as LIFETIME, Mut as MUT, Ref as REF, This as THIS};

    let get_type = |kind: &TokenKind| match kind {
        TokenKind::Symbol(Symbol::And) => Part::Ref,
        TokenKind::Keyword(Keyword::This) => Part::This,
        TokenKind::Keyword(Keyword::Mut) => Part::Mut,
        TokenKind::Lifetime(_) => Part::Lifetime,
        _ => Part::Other,
    };

    let ty = ThisType::HAS_THIS;

    let base = get_type(cursor.kind());
    let first = get_type(&cursor.nth(1).kind);
    let second = get_type(&cursor.nth(2).kind);
    let third = get_type(&cursor.nth(3).kind);
    match (base, first, second, third) {
        (THIS, ..) => {
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis { ty, lifetime: None })
        }
        (MUT, THIS, ..) => {
            cursor.bump_keyword(Keyword::Mut);
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis {
                ty: ty.add(ThisType::HAS_MUT),
                lifetime: None,
            })
        }
        (REF, THIS, ..) => {
            cursor.bump_symbol(Symbol::And);
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis {
                ty: ty.add(ThisType::HAS_REF),
                lifetime: None,
            })
        }
        (REF, LIFETIME, THIS, ..) => {
            cursor.bump_symbol(Symbol::And);
            let lifetime = try_lifetime(cursor);
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis {
                ty: ty.add(ThisType::HAS_REF),
                lifetime,
            })
        }
        (REF, MUT, THIS, ..) => {
            cursor.bump_symbol(Symbol::And);
            cursor.bump_keyword(Keyword::Mut);
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis {
                ty: ty.add(ThisType::HAS_REF | ThisType::HAS_MUT),
                lifetime: None,
            })
        }
        (REF, LIFETIME, MUT, THIS) => {
            cursor.bump_symbol(Symbol::And);
            let lifetime = try_lifetime(cursor);
            cursor.bump_keyword(Keyword::Mut);
            cursor.bump_keyword(Keyword::This);
            Some(ParameterThis {
                ty: ty.add(ThisType::HAS_REF | ThisType::HAS_MUT),
                lifetime,
            })
        }
        _ => None,
    }
}

/// `( [this-parameter ,] parameter, ... )`. The `this` parameter is only allowed in a method, and first.
/// Optional parameters (`name type = default`) must follow all required ones.
fn parameters<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    policy: ThisParameter,
) -> AbortResult<(ParameterThis, Vec<Parameter>)> {
    let mut index = 0usize;
    let mut seen_optional = false;
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, |parser| {
        let position = index;
        index += 1;

        let start = parser.cursor().span();
        if let Some(this) = this_parameter(parser.cursor()) {
            if policy == ThisParameter::Forbidden || position != 0 {
                let span = start.combine(parser.cursor().prev_span().unwrap_or(start));
                return Err(fault_at(
                    parser.cursor(),
                    FaultKind::ThisNotFirstParameter,
                    span,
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

    let mut this = None;
    let mut parameters = vec![];
    for item in items {
        match item {
            ParameterItem::This(val) => this = Some(val),
            ParameterItem::Parameter(parameter) => parameters.push(parameter),
        }
    }

    let this = this.unwrap_or_default();
    Ok((this, parameters))
}

/// `name type` or `name type = default`
pub(crate) fn parameter<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<Parameter> {
    let attributes = Arr::from_vec(leading_attributes(parser)?);
    let mutable = if parser.cursor().eat(&TokenKind::Keyword(Keyword::Mut)) {
        Mutable::Mut
    } else {
        Mutable::Immut
    };
    let name = expect_ident(parser.cursor())?;
    let ty = ty(parser)?;
    let default = if parser.cursor().eat_symbol(Symbol::Assign) {
        Some(expression(parser)?)
    } else {
        None
    };

    Ok(Parameter {
        attributes,
        mutable,
        name,
        ty,
        default,
    })
}

/// One member of a method block: a method or impl, or in the block of a declaration (`declaring`) a type.
fn block_entry<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
    declaring: Option<&Owner>,
    statements: &mut Vec<StatementId>,
) -> AbortResult {
    let attributes = leading_attributes(parser)?;
    if let Some(owner) = declaring
        && let Some(keyword) = at_member_type(parser.cursor())
    {
        return member_type(parser, keyword, owner, attributes, statements);
    }

    let member = method_block_item(parser, receiver)?;
    if !parser.add_attributes(member, attributes.clone()) {
        report_unplaced(parser, &attributes);
    }
    statements.push(member);
    Ok(())
}

pub(crate) fn method_block_member<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<StatementId> {
    let attributes = leading_attributes(parser)?;
    let member = method_block_item(parser, receiver)?;
    if !parser.add_attributes(member, attributes.clone()) {
        report_unplaced(parser, &attributes);
    }

    Ok(member)
}

fn method_block_item<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    receiver: &TypeNode,
) -> AbortResult<StatementId> {
    if parser.cursor().at(&TokenKind::Keyword(Keyword::Impl)) {
        return impl_definition(parser, receiver);
    }
    if at_member_type(parser.cursor()).is_some() {
        return Err(fault_here(parser.cursor(), FaultKind::MisplacedMemberType));
    }

    let start = parser.cursor().span();
    let visibility = visibility(parser.cursor())?;
    if at_associated_constant(parser.cursor()) {
        return block_constant(parser, visibility, receiver.clone());
    }
    let modifier = function_modifier(parser.cursor());
    let safety = function_safety(parser.cursor());
    let asyncness =
        Asyncness::from_keyword(parser.cursor().eat(&TokenKind::Keyword(Keyword::Async)));

    if cast_starts_at(parser.cursor(), 0) {
        return cast_rest(parser, start, visibility, modifier, receiver.clone());
    }

    let name = expect_ident(parser.cursor())?;
    let head = Head::new(start, visibility, modifier, safety, asyncness);
    function_rest(parser, head, name, Some(receiver.clone()))
}

/// What comes before the name of a function: the start of the statement and its prefixes.
struct Head {
    start: Span,
    visibility: Visibility,
    modifier: TypeModifier,
    safety: Safety,
    asyncness: Asyncness,
}

impl Head {
    fn new(
        start: Span,
        visibility: Visibility,
        modifier: TypeModifier,
        safety: Safety,
        asyncness: Asyncness,
    ) -> Self {
        Self {
            start,
            visibility,
            modifier,
            safety,
            asyncness,
        }
    }
}

/// Whether `const` starts an associated constant, `const NAME Type`, and not a `const` function.
pub(crate) fn at_associated_constant(cursor: &mut FaultCursor) -> bool {
    matches!(cursor.kind(), TokenKind::Keyword(Keyword::Const))
        && matches!(cursor.nth(1).kind, TokenKind::Ident(_))
        && matches!(cursor.nth(2).kind, ref next if starts_type(next))
        && !matches!(
            cursor.nth(2).kind,
            TokenKind::Symbol(Symbol::RoundOpen | Symbol::Lesser)
        )
}

/// `const NAME Type [=> value]`, at the `const` (GRAMMAR 2.3).
pub(crate) fn associated_constant<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(InnerFunctionSignature, Option<BodyId>)> {
    let start = parser.cursor().span();
    parser.cursor().bump_keyword(Keyword::Const);
    let name = expect_ident(parser.cursor())?;
    let return_type = ty(parser)?;
    let body = if parser.cursor().at_symbol(Symbol::Arrow) {
        Some(arrow_body(parser)?)
    } else {
        None
    };
    finish_statement(parser.cursor())?;

    let signature = InnerFunctionSignature {
        span: span_since(parser, start),
        head: span_since(parser, start),
        attributes: Arr::new(),
        lifetimes: Arr::new(),
        name,
        kind: FunctionKind::Constant,
        // what a function without a modifier has
        modifier: TypeModifier::Mut,
        asyncness: Asyncness::Sync,
        safety: Safety::Safe,
        generics: Arr::new(),
        parameters: Arr::new(),
        return_type,
        this_bounds: Arr::new(),
        head_bounds: Arr::new(),
        block_generics: Arr::new(),
        constant: false,
        contracts: Arr::new(),
        visibility: Visibility::default(),
    };
    Ok((signature, body))
}

/// `[vis] const NAME Type => value` in a method block, at the `const`: a constant of `receiver` itself. It
/// belongs to the type the way a method does.
fn block_constant<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    visibility: Visibility,
    receiver: TypeNode,
) -> AbortResult<StatementId> {
    let (mut signature, body) = associated_constant(parser)?;
    let Some(body) = body else {
        return Err(expected(
            parser.cursor(),
            "`=>` and the value of the constant",
        ));
    };
    signature.kind = FunctionKind::Method {
        ty: receiver,
        this: ParameterThis::default(),
    };
    signature.constant = true;
    signature.visibility = visibility;
    let span = signature.span;
    let function = parser.alloc_function(Function::new(signature, body));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Function(function), span)))
}

/// The associated constant of an impl, which always has a value, as a function statement.
pub(crate) fn constant_member<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<StatementId> {
    let (signature, body) = associated_constant(parser)?;
    let Some(body) = body else {
        return Err(expected(
            parser.cursor(),
            "`=>` and the value of the constant",
        ));
    };
    let span = signature.span;
    let function = parser.alloc_function(Function::new(signature, body));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Function(function), span)))
}

/// Everything after the name. `receiver` is the type of a method.
fn function_rest<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
    head: Head,
    name: Ident,
    receiver: Option<TypeNode>,
) -> AbortResult<StatementId> {
    let Head {
        start,
        visibility,
        modifier,
        safety,
        asyncness,
    } = head;
    let mut signature = signature_rest(parser, visibility, modifier, name, receiver)?;
    signature.asyncness = asyncness;
    signature.safety = safety;
    signature.head = span_since(parser, start);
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

    let head = span_since(parser, start);
    let body = function_body(parser)?;
    finish_statement(parser.cursor())?;

    let span = span_since(parser, start);
    let signature = InnerFunctionSignature {
        span,
        head,
        attributes: Arr::new(),
        lifetimes: Arr::new(),
        name,
        kind: FunctionKind::Cast {
            ty: receiver.clone(),
        },
        modifier,
        asyncness: Asyncness::Sync,
        safety: Safety::Safe,
        generics: Arr::from_vec(vec![]),
        parameters: Arr::from_vec(parameters),
        return_type: receiver,
        this_bounds: Arr::new(),
        head_bounds: Arr::new(),
        block_generics: Arr::new(),
        constant: false,
        contracts: Arr::new(),
        visibility,
    };

    let function = parser.alloc_function(Function::new(signature, body));
    Ok(parser.alloc_statement(Spanned::new(StatementKind::Function(function), span)))
}
