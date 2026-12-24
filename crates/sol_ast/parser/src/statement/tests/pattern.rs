use crate::statement::pattern::*;
use crate::tests::{Run, run};
use crate::{AbortResult, FaultKind, FaultTag, HasCursor};
use ast::{DeclareKind, DeclarePattern, TypeModifier, TypeNodeKind};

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
        DeclareKind::Constructor {
            name,
            generics,
            fields,
            rest,
        } => format!(
            "{}{}{}",
            name.as_str(),
            if generics.is_empty() { "" } else { "<..>" },
            show_fields(fields, rest.is_present())
        ),
        DeclareKind::NamedTuple { fields, rest } => show_fields(fields, rest.is_present()),
    };
    let ty = match pattern.ty.as_ref().map(|ty| &ty.kind) {
        None => String::new(),
        Some(TypeNodeKind::Internal(t)) => format!(" {}", t.as_str()),
        Some(TypeNodeKind::Custom(name)) => format!(" {}", &**name),
        Some(_) => " <type>".to_string(),
    };
    format!("{modifier}{kind}{ty}")
}

fn show_fields(fields: &[ast::FieldPattern], rest: bool) -> String {
    let mut items: Vec<_> = fields
        .iter()
        .map(|field| match (&field.name, &field.pattern) {
            (Some(name), Some(pattern)) => format!("{}: {}", name.as_str(), show(pattern)),
            (Some(name), None) => format!("{}:", name.as_str()),
            (None, Some(pattern)) => show(pattern),
            (None, None) => String::new(),
        })
        .collect();
    if rest {
        items.push("..".to_string());
    }
    format!("({})", items.join(", "))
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
    assert!(matches!(
        pattern.ty.map(|ty| ty.kind),
        Some(TypeNodeKind::Internal(_))
    ));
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
    assert!(faults[0].kind.tag() == FaultTag::ExpectedPatternStart);
    assert_eq!(left, ":= x");
    let shown = result.map(|p| show(&p)).unwrap_or_default();
    assert_eq!(shown, "(a, c)");
}

#[test]
fn a_nested_tuple_is_a_pattern_of_its_own() {
    let Run {
        result,
        faults,
        left,
    } = run("((a, b), mut c) := x", |p| declare_pattern(p));
    assert!(faults.is_empty(), "{faults:?}");
    assert_eq!(left, ":= x");
    assert_eq!(
        result.map(|p| show(&p)).unwrap_or_default(),
        "((a, b), mut c)"
    );
}

#[test]
fn an_uppercase_name_before_brackets_is_a_destructure() {
    for (src, shown) in [
        ("Wrapper(inner) := x", "Wrapper(inner)"),
        ("Triple(first, ..) := x", "Triple(first, ..)"),
        ("Unit(..) := x", "Unit(..)"),
        (
            "Run(result:, faults: found, ..) := x",
            "Run(result:, faults: found, ..)",
        ),
        ("Wrapper<int>(inner:) := x", "Wrapper<..>(inner:)"),
        ("(id:, name: n) := x", "(id:, name: n)"),
        ("(id:, ..) := x", "(id:, ..)"),
        // the parser takes both kinds of field; whether the type has named ones is for the checker
        ("Rect(w, h: v) := x", "Rect(w, h: v)"),
    ] {
        let Run {
            result,
            faults,
            left,
        } = run(src, |p| declare_pattern(p));
        assert!(faults.is_empty(), "{src}: {faults:?}");
        assert_eq!(left, ":= x", "{src}");
        assert_eq!(result.map(|p| show(&p)).unwrap_or_default(), shown, "{src}");
    }
}

#[test]
fn a_lowercase_or_const_name_before_parentheses_is_a_variable_with_a_type() {
    let Run { result, left, .. } = run("pair (int, int) := x", |p| declare_pattern(p));
    let pattern = result.expect("a pattern");
    assert!(matches!(pattern.kind, DeclareKind::Variable(_)));
    assert!(pattern.ty.is_some());
    assert_eq!(left, ":= x");

    let Run { result, left, .. } = run("const ORIGIN (int, int) := x", |p| declare_pattern(p));
    let pattern = result.expect("a pattern");
    assert!(matches!(pattern.kind, DeclareKind::Variable(_)));
    assert_eq!(pattern.modifier, TypeModifier::Comptime);
    assert!(pattern.ty.is_some());
    assert_eq!(left, ":= x");
}

#[test]
fn a_rest_must_be_the_last_entry() {
    // the list recovers per entry, so the pattern is still returned
    let Run { faults, .. } = run("Triple(.., last) := x", |p| declare_pattern(p));
    assert!(
        matches!(faults[0].kind, FaultKind::RestNotLast),
        "{faults:?}"
    );
}

#[test]
fn an_empty_constructor_pattern_is_a_fault() {
    let r = fails("Wrapper() := x");
    assert!(matches!(
        r.faults[0].kind,
        FaultKind::EmptyConstructorPattern
    ));
    // a leading `{` is a block, never a pattern (GRAMMAR 6, rule 7)
    fails("{} := x");
}

#[test]
fn mut_in_front_of_a_constructor_pattern_is_a_fault() {
    let r = fails("mut Wrapper(a) := x");
    assert!(matches!(
        r.faults[0].kind,
        FaultKind::MutOnConstructorPattern
    ));
    fails("mut (id:) := x");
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
