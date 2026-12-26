//! The whole HIR printout of each piece of sugar lowering takes out, so a node too many or too few is seen
//! (GRAMMAR 5, pipeline plan "Resolve and HIR").

use super::lower::lowered;

fn assert_printout(source: &str, expected: &str) {
    let (text, tags) = lowered(source);
    assert!(tags.is_empty(), "{tags:?}\n{text}");
    assert_eq!(
        text, expected,
        "\n--- source\n{source}\n--- printout\n{text}"
    );
}

#[test]
fn lifetimes_print_after_the_name_and_in_a_where_clause() {
    assert_printout(
        "struct Pair<T>&['a, 'b: 'a](a &'a T, b &'b T)",
        "struct Pair<T>&['a, 'b: 'a](a &'a T, b &'b T)\n",
    );
    assert_printout(
        "pick(a &'a int, b &'b int) &'a int where 'b: 'a => b",
        "pick(a &'a int, b &'b int) &'a int where 'b: 'a => {\n    b\n}\n",
    );
}

#[test]
fn a_for_loop_takes_items_from_an_iterator_until_none() {
    assert_printout(
        "f(xs [dyn]int) {\n    for x in xs { x }\n}",
        r#"f(xs [dyn]int) none => {
    {
        mut iterator := IntoIterator.intoIter(xs)  // desugared: for loop
        for {
            match Iterator.next(&mut iterator) {
                Option.Some(x) => {
                    x
                },
                Option.None => break,
            }                               // desugared: for loop
        }                                   // desugared: for loop
    }                                       // desugared: for loop
}
"#,
    );
}

#[test]
fn a_for_loop_with_an_index_enumerates_the_iterator() {
    assert_printout(
        "f(xs [dyn]int) {\n    for i, x in xs { i }\n}",
        r#"f(xs [dyn]int) none => {
    {
        mut iterator := Iterator.enumerate(IntoIterator.intoIter(xs))  // desugared: for loop
        for {
            match Iterator.next(&mut iterator) {
                Option.Some((i, x)) => {
                    i
                },
                Option.None => break,
            }                               // desugared: for loop
        }                                   // desugared: for loop
    }                                       // desugared: for loop
}
"#,
    );
}

#[test]
fn a_while_loop_breaks_when_its_condition_is_false() {
    assert_printout(
        "f(n int) {\n    for n > 0 { n }\n}",
        r#"f(n int) none => {
    for {
        if n > 0 {
            n
        } else {
            break
        }                                   // desugared: while loop
    }                                       // desugared: while loop
}
"#,
    );
}

#[test]
fn a_question_mark_continues_with_the_value_or_returns_the_residual() {
    assert_printout(
        "f(v ?int) ?int {\n    x := v?\n    Some(x)\n}",
        r#"f(v ?int) ?int => {
    x := match Try.branch(v) {
        ControlFlow.Continue(value) => value,
        ControlFlow.Break(residual) => return Try.fromResidual(residual),
    }                                       // desugared: `?`
    Option.Some(x)
}
"#,
    );
}

#[test]
fn copy_is_a_call_of_the_copy_method() {
    assert_printout(
        "f(v int) int => v.copy",
        r#"f(v int) int => {
    Copy.copy(v)                            // desugared: `.copy`
}
"#,
    );
}

#[test]
fn a_closure_takes_it_and_captures_what_it_reads() {
    assert_printout(
        "f(base int) {\n    add := Fn{it + base}\n}",
        r#"f(base int) none => {
    add := Fn{ it => {
        it + base
    } }
}
"#,
    );
}

#[test]
fn a_closure_in_a_closure_captures_through_the_outer_one() {
    assert_printout(
        "f(base int) {\n    outer := Fn{a => Fn{b => a + b + base}}\n}",
        r#"f(base int) none => {
    outer := Fn{ a => {
        Fn{ b => {
            (a + b) + base
        } }
    } }
}
"#,
    );
}

#[test]
fn a_generator_is_a_closure_handed_to_the_cast_with_its_iterable() {
    assert_printout(
        "f(xs [dyn]int, base int) {\n    ys := [dyn]int.[for x in xs => x + base]\n}",
        r#"f(xs [dyn]int, base int) none => {
    ys := [dyn]int.[for xs => generator{ x => x + base }]  // desugared: generator
}
"#,
    );
}

#[test]
fn a_function_of_an_extern_block_is_a_signature() {
    assert_printout(
        "extern \"C\" (\n    abs(x i32) i32\n    unsafe stop()\n)",
        "extern \"C\" abs(x i32) i32\nextern \"C\" unsafe stop() none\n",
    );
}

/// GRAMMAR 5.10: the type of a closure parameter is optional, and kept.
#[test]
fn a_closure_keeps_the_types_written_on_its_parameters() {
    assert_printout(
        "f() {\n    add := Fn{a int, b => a + b}\n}",
        r#"f() none => {
    add := Fn{ a int, b => {
        a + b
    } }
}
"#,
    );
}
