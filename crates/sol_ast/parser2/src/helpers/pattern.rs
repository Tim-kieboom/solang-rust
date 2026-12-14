//! Patterns for declarations and loops (GRAMMAR 4.1).
//!
//! ```text
//! declare_pattern = [modifier] pattern [type]
//! pattern         = IDENT | '_' | '(' sep([modifier] (IDENT | '_'), ',') ')'
//! ```
//!
//! The pattern productions stop in front of `:=` / `in` / `,`: the statement or loop that called them
//! decides what must follow.

use ast::{DeclareKind, DeclarePattern, FaultKind, TypeModifier};
use tokenizer::{
    Cursor,
    token::{Ident, TokenKind, keyword::Keyword, symbol::Symbol},
};
use utils::collections::array::Arr;

use crate::{
    AbortResult, HasCursor, Report,
    helpers::expect::fault_here,
    list,
    helpers::ty::{starts_type, ty},
};

/// Consumes an optional `mut` or `const`. Immutable is the default.
pub fn modifier<F: From<tokenizer::error::TokenFault>>(
    cursor: &mut Cursor<'_, '_, F>,
) -> TypeModifier {
    if cursor.eat(&TokenKind::Keyword(Keyword::Mut)) {
        TypeModifier::Mut
    } else if cursor.eat(&TokenKind::Keyword(Keyword::Const)) {
        TypeModifier::Comptime
    } else {
        TypeModifier::Immut
    }
}

/// `[mod] pattern [type]`, as it stands before the `:=` of a declaration.
pub fn declare_pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, true)
}

/// `[mod] pattern` without a type, for loop bindings (`for index, element in ...`).
pub fn binding_pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
) -> AbortResult<DeclarePattern> {
    pattern(parser, false)
}

fn pattern<'src, 'a, P: HasCursor<'src, 'a>>(
    parser: &mut P,
    allow_type: bool,
) -> AbortResult<DeclarePattern> {
    let modifier = modifier(parser.cursor());
    let kind = match parser.cursor().kind().clone() {
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            name_kind(ident)
        }
        TokenKind::Symbol(Symbol::RoundOpen) => {
            if modifier != TypeModifier::Immut {
                // `mut (a, b)` is ambiguous about which elements are mutable
                let span = parser.cursor().span();
                let kind = FaultKind::MutOnConstructorPattern;
                return Err(parser.cursor().faults_mut().error(kind, span));
            }
            tuple(parser)?
        }
        other => {
            let span = parser.cursor().span();
            let kind = FaultKind::ExpectedPatternStart(other.to_string().into());
            return Err(parser.cursor().faults_mut().error(kind, span));
        }
    };

    let ty = if allow_type && starts_type(parser.cursor().kind()) {
        Some(ty(parser)?)
    } else {
        None
    };

    Ok(DeclarePattern { kind, ty, modifier })
}

fn name_kind(ident: Ident) -> DeclareKind {
    if ident.as_str() == "_" {
        DeclareKind::Discard
    } else {
        DeclareKind::Variable(ident)
    }
}

/// `(a, mut b, _)`: every element is a name or `_` with an optional modifier.
fn tuple<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<DeclareKind> {
    let open_span = parser.cursor().span();
    let items = list(parser, Symbol::RoundOpen, Symbol::RoundClose, tuple_element)?;
    if items.is_empty() {
        let kind = FaultKind::Custom("a tuple pattern needs at least one element".into());
        return Err(parser.cursor().faults_mut().error(kind, open_span));
    }

    Ok(DeclareKind::Tuple(Arr::from_vec(items)))
}

fn tuple_element<'src, 'a, P: HasCursor<'src, 'a>>(parser: &mut P) -> AbortResult<DeclarePattern> {
    let modifier = modifier(parser.cursor());
    match parser.cursor().kind().clone() {
        TokenKind::Ident(ident) => {
            parser.cursor().bump();
            Ok(DeclarePattern {
                kind: name_kind(ident),
                ty: None,
                modifier,
            })
        }
        TokenKind::Symbol(Symbol::RoundOpen) => Err(fault_here(
            parser.cursor(),
            "nested tuple patterns are not supported",
        )),
        other => {
            let span = parser.cursor().span();
            let kind = FaultKind::ExpectedPatternStart(other.to_string().into());
            Err(parser.cursor().faults_mut().error(kind, span))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::testing::{Run, run};
    use ast::TypeNode;

    /// Compact text for a pattern: `mut a`, `_`, `const a u8`, `(a, mut b)`.
    fn show(pattern: &DeclarePattern) -> String {
        let modifier = match pattern.modifier {
            TypeModifier::Mut => "mut ",
            TypeModifier::Comptime => "const ",
            TypeModifier::Immut => "",
        };
        let kind = match &pattern.kind {
            DeclareKind::Discard => "_".to_string(),
            DeclareKind::Variable(name) => name.as_str().to_string(),
            DeclareKind::Tuple(items) => {
                let items: Vec<_> = items.iter().map(show).collect();
                format!("({})", items.join(", "))
            }
        };
        let ty = match &pattern.ty {
            None => String::new(),
            Some(TypeNode::Internal(t)) => format!(" {}", t.as_str()),
            Some(TypeNode::Custom(name)) => format!(" {}", &**name),
            Some(_) => " <type>".to_string(),
        };
        format!("{modifier}{kind}{ty}")
    }

    fn declare(src: &str) -> (String, String) {
        let Run {
            result,
            faults,
            left,
        } = run(src, |p| declare_pattern(p));
        assert!(
            faults.is_empty(),
            "{src}: {:?}",
            faults
                .iter()
                .map(|f| f.kind.to_string())
                .collect::<Vec<_>>()
        );
        (
            result
                .map(|p| show(&p))
                .unwrap_or_else(|_| "<abort>".into()),
            left,
        )
    }

    fn fails(src: &str) -> Run<AbortResult<DeclarePattern>> {
        let run = run(src, |p| declare_pattern(p));
        assert!(run.result.is_err(), "{src}");
        assert_eq!(
            run.faults.len(),
            1,
            "{src}: {:?}",
            run.faults
                .iter()
                .map(|f| f.kind.to_string())
                .collect::<Vec<_>>()
        );
        run
    }

    #[test]
    fn names_and_discard() {
        assert_eq!(declare("a := 1"), ("a".into(), ":= 1".into()));
        assert_eq!(declare("_ := 1"), ("_".into(), ":= 1".into()));
        assert_eq!(declare("_name := 1"), ("_name".into(), ":= 1".into()));
    }

    #[test]
    fn modifiers() {
        assert_eq!(declare("mut a := 1").0, "mut a");
        assert_eq!(declare("const a := 1").0, "const a");
        assert_eq!(declare("mut _ := 1").0, "mut _");
    }

    #[test]
    fn typed() {
        assert_eq!(declare("a int := 1"), ("a int".into(), ":= 1".into()));
        assert_eq!(declare("mut a char := 'f'").0, "mut a char");
        assert_eq!(declare("const a u8 := 1").0, "const a u8");
        assert_eq!(declare("a Data := x").0, "a Data");
        assert_eq!(declare("a List<int> := x").0, "a <type>");
        assert_eq!(declare("a &mut int := x").0, "a <type>");
        assert_eq!(declare("a [_]int := x").0, "a <type>");
        assert_eq!(declare("v (int, int) := x").0, "v <type>");
    }

    #[test]
    fn the_modifier_is_stored_on_the_pattern() {
        let run = run("mut a int := 1", |p| declare_pattern(p));
        let pattern = run.result.unwrap_or_else(|_| unreachable!());
        assert_eq!(pattern.modifier, TypeModifier::Mut);
        assert!(matches!(pattern.ty, Some(TypeNode::Internal(_))));
    }

    #[test]
    fn tuple_patterns() {
        assert_eq!(declare("(a, b) := x").0, "(a, b)");
        assert_eq!(declare("(a, mut b) := x").0, "(a, mut b)");
        assert_eq!(declare("(_, b, const c) := x").0, "(_, b, const c)");
        assert_eq!(declare("(a) := x").0, "(a)");
        assert_eq!(declare("(a, b,) := x").0, "(a, b)");
        assert_eq!(declare("(\n a,\n b,\n) := x").0, "(a, b)");
        assert_eq!(declare("(a, b) := x").1, ":= x");
    }

    #[test]
    fn the_type_of_a_tuple_pattern_is_parsed_too() {
        assert_eq!(declare("(a, b) (int, int) := x").0, "(a, b) <type>");
    }

    #[test]
    fn binding_patterns_never_take_a_type() {
        let Run {
            result,
            faults,
            left,
        } = run("mut x in list", |p| binding_pattern(p));
        assert!(faults.is_empty());
        assert_eq!(result.map(|p| show(&p)).unwrap_or_default(), "mut x");
        assert_eq!(left, "in list");

        // an identifier after the name is not swallowed as a type
        let Run { result, left, .. } = run("x y", |p| binding_pattern(p));
        assert_eq!(result.map(|p| show(&p)).unwrap_or_default(), "x");
        assert_eq!(left, "y");
    }

    #[test]
    fn a_pattern_in_front_of_a_comma_is_a_loop_binding() {
        let Run { result, left, .. } = run("i, x in list", |p| binding_pattern(p));
        assert_eq!(result.map(|p| show(&p)).unwrap_or_default(), "i");
        assert_eq!(left, ", x in list");
    }

    #[test]
    fn errors() {
        // not a pattern
        let r = fails("1 := 2");
        assert_eq!(r.left, "1 := 2");
        assert!(matches!(
            r.faults[0].kind,
            FaultKind::ExpectedPatternStart(_)
        ));
        fails(":= 1");
        fails("");
        fails("mut");
        fails("mut 1");
        // `mut` on a constructor pattern
        let r = fails("mut (a, b) := x");
        assert!(matches!(
            r.faults[0].kind,
            FaultKind::MutOnConstructorPattern
        ));
        let r = fails("const (a, b) := x");
        assert!(matches!(
            r.faults[0].kind,
            FaultKind::MutOnConstructorPattern
        ));
        // empty tuple
        fails("() := x");
    }

    #[test]
    fn a_bad_tuple_element_does_not_lose_the_others() {
        let Run {
            result,
            faults,
            left,
        } = run("(a, 1, c) := x", |p| declare_pattern(p));
        assert_eq!(faults.len(), 1);
        assert_eq!(left, ":= x");
        let shown = result.map(|p| show(&p)).unwrap_or_default();
        assert_eq!(shown, "(a, c)");
    }

    #[test]
    fn a_nested_tuple_is_one_fault_and_the_other_elements_survive() {
        let Run {
            result,
            faults,
            left,
        } = run("((a, b), c) := x", |p| declare_pattern(p));
        assert_eq!(faults.len(), 1);
        assert_eq!(left, ":= x");
        assert_eq!(result.map(|p| show(&p)).unwrap_or_default(), "(c)");
    }

    #[test]
    fn modifier_helper_consumes_only_a_modifier() {
        let Run { result, left, .. } = run("mut a", |p| modifier(p.cursor()));
        assert_eq!(result, TypeModifier::Mut);
        assert_eq!(left, "a");
        let Run { result, left, .. } = run("a", |p| modifier(p.cursor()));
        assert_eq!(result, TypeModifier::Immut);
        assert_eq!(left, "a");
    }
}
