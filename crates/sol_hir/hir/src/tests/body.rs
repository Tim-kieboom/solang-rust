use ast::Mutable;
use vocab::Literal;

use super::{IMMUTABLE, ident, owners, span};
use crate::{
    BodyBuilder, BodyId, BodyKind, DesugarKind, ExpressionKind, Origin, Path, PatternKind,
    Resolution,
};

fn builder(index: u32) -> BodyBuilder {
    BodyBuilder::new(
        BodyId::new(owners().first, index),
        BodyKind::Function,
        span(),
    )
}

#[test]
fn a_body_keeps_its_parameters_in_call_order_and_its_value() {
    let mut body = builder(0);
    let left = body.param(ident("left"), IMMUTABLE);
    let right = body.param(ident("right"), Mutable::Mut);
    let _scratch = body.local(ident("scratch"), IMMUTABLE);
    let read = body.expression(
        ExpressionKind::Path(Path::new(Resolution::Local(left), span())),
        span(),
    );
    let body = body.finish(read);

    assert_eq!(body.parameters(), [left, right]);
    assert_eq!(body.value(), read);
    assert_eq!(body.local(right).mutable, Mutable::Mut);
    assert_eq!(body.locals().count(), 3);
}

#[test]
fn nodes_read_back_what_was_allocated() {
    let mut body = builder(0);
    let one = body.expression(ExpressionKind::Literal(Literal::Int(1)), span());
    let wild = body.pattern(PatternKind::Wild, span());
    let body = body.finish(one);

    assert!(matches!(
        body.expression(one).kind,
        ExpressionKind::Literal(Literal::Int(1))
    ));
    assert!(body.expression(one).origin.is_source());
    assert_eq!(body.pattern(wild).kind, PatternKind::Wild);
}

#[test]
fn a_desugared_node_names_the_sugar_it_came_from() {
    let mut body = builder(0);
    let unit = body.desugared(
        ExpressionKind::Unit,
        span(),
        Origin::desugar(DesugarKind::ForLoop, span()),
    );
    let body = body.finish(unit);

    assert_eq!(
        body.expression(unit).origin,
        Origin::Desugar {
            kind: DesugarKind::ForLoop,
            source: span(),
        }
    );
}

#[test]
fn a_body_with_an_error_node_says_so() {
    let mut clean = builder(0);
    let unit = clean.expression(ExpressionKind::Unit, span());
    assert!(!clean.finish(unit).has_errors());

    let mut broken = builder(0);
    let error = broken.expression(ExpressionKind::Error, span());
    assert!(broken.finish(error).has_errors());

    let mut bad_pattern = builder(0);
    let unit = bad_pattern.expression(ExpressionKind::Unit, span());
    bad_pattern.pattern(PatternKind::Error, span());
    assert!(bad_pattern.finish(unit).has_errors());
}

#[test]
fn only_a_wildcard_or_a_plain_binding_matches_everything() {
    let mut body = builder(0);
    let local = body.local(ident("x"), IMMUTABLE);
    let wild = body.pattern(PatternKind::Wild, span());
    let plain = body.pattern(
        PatternKind::Binding {
            local,
            mutable: IMMUTABLE,
            sub: None,
        },
        span(),
    );
    let tested = body.pattern(
        PatternKind::Binding {
            local,
            mutable: IMMUTABLE,
            sub: Some(wild),
        },
        span(),
    );
    let literal = body.pattern(PatternKind::Literal(Literal::Int(1)), span());
    let unit = body.expression(ExpressionKind::Unit, span());
    let body = body.finish(unit);

    assert!(body.pattern(wild).binds_everything());
    assert!(body.pattern(plain).binds_everything());
    assert!(!body.pattern(tested).binds_everything());
    assert!(!body.pattern(literal).binds_everything());
}
