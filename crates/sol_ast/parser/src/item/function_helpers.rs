use ast::{Lifetime, Parameter, ParameterThis, TypeNode, Visibility};
use tokenizer::token::{TokenKind, keyword::Keyword, symbol::Symbol};
use utils::span::Span;

use crate::{AbortResult, FaultCursor, HasCursor, StatementHost, ty, visibility_restriction};

/// Where a free function sits. A nested function (inside a body) cannot have a visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FunctionScope {
    File,
    Nested,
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

/// `pub`, `pub(crate)`, `pub(super)`, or nothing (private).
pub(crate) fn visibility(cursor: &mut FaultCursor) -> AbortResult<Visibility> {
    if !cursor.eat(&TokenKind::Keyword(Keyword::Pub)) {
        return Ok(Visibility::Private);
    }

    Ok(visibility_restriction(cursor)?.unwrap_or(Visibility::Pub))
}

/// `A + B + C`
pub(super) fn bounds<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
    parser: &mut P,
) -> AbortResult<(Vec<TypeNode>, Vec<Lifetime>)> {
    fn get_bound<'source, 'sinks, P: StatementHost<'source, 'sinks>>(
        parser: &mut P,
        bounds: &mut Vec<TypeNode>,
        lifetimes: &mut Vec<Lifetime>,
    ) -> AbortResult {
        match parser.cursor().kind() {
            TokenKind::Lifetime(lifetime) => {
                lifetimes.push(Lifetime::new(lifetime.clone()));
                parser.cursor().bump();
            }
            _ => bounds.push(ty(parser)?),
        };
        Ok(())
    }

    let mut bounds = vec![];
    let mut lifetimes = vec![];
    get_bound(parser, &mut bounds, &mut lifetimes)?;
    while parser.cursor().eat_symbol(Symbol::Add) {
        get_bound(parser, &mut bounds, &mut lifetimes)?;
    }

    Ok((bounds, lifetimes))
}

pub(super) enum ParameterItem {
    This(ParameterThis),
    Parameter(Parameter),
}

/// Whether a parameter list may start with `this`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ThisParameter {
    Allowed,
    Forbidden,
}

impl ThisParameter {
    pub(super) fn allowed_for(is_method: bool) -> Self {
        if is_method {
            Self::Allowed
        } else {
            Self::Forbidden
        }
    }
}
