//! Implicit traits (GRAMMAR 5.14).

use super::const_statements::gives;
use super::printing::prints;
use super::typeck_bodies::assert_faults;
use typeck::TypeFaultTag;

const POINT: &str = "struct Point(x int, y int)\n";

#[test]
fn a_struct_compares_without_an_impl() {
    prints(
        &format!(
            "{POINT}pub main() {{\n    a := Point(x: 1, y: 2)\n    b := Point(x: 1, y: 3)\n    println(a == a)\n    println(a == b)\n    println(a != b)\n}}"
        ),
        "true\nfalse\ntrue\n",
    );
}

#[test]
fn a_struct_and_a_generic_one_have_debug() {
    prints(
        "struct Point(x int, y bool)\nPoint::impl Display {\n    fmt(&this, f &mut Formatter&) Res<none, FmtError> => this.debug(f)\n}\nstruct Wrapper<T>(value T)\nstruct Show(w Wrapper<Point>)\nShow::impl Display {\n    fmt(&this, f &mut Formatter&) Res<none, FmtError> => this.debug(f)\n}\npub main() {\n    println(Point(x: 7, y: true))\n    println(Show(w: Wrapper<Point>(value: Point(x: 1, y: false))))\n}",
        "Point(x: 7, y: true)\nShow(w: Wrapper<Point>(value: Point(x: 1, y: false)))\n",
    );
}

#[test]
fn what_is_implicit_meets_a_bound() {
    gives(
        &format!(
            "{POINT}f<T: Clone + Debug + Hash + PartialEq + Eq>() {{}}\ng() {{ f<Point>() }}\nenum Color (Red, Green)\nh<T: Clone>() {{}}\ni() {{ h<Color>() }}"
        ),
        &[],
    );
}

#[test]
fn a_struct_has_no_order_and_a_float_field_no_eq() {
    gives(
        &format!("{POINT}f(a Point, b Point) bool => a < b"),
        &["NotYetSupported"],
    );
    gives(
        "struct Reading(value f64)\nf(a Reading, b Reading) bool => a == b\ng<T: Eq>() {}\nh() { g<Reading>() }",
        &["BoundNotMet"],
    );
}

#[test]
fn an_excluded_trait_spreads_to_what_holds_the_type() {
    gives(
        "#[no(Clone)] struct Lease(id int)\nstruct Session(id int, lease Lease)\nf<T: Clone>() {}\ng() { f<Session>() }",
        &["BoundNotMet"],
    );
    // excluding what the type does not get anyway is fine
    gives("#[no(PartialOrd)] struct A()", &[]);
    gives("#[no(NoSuchTrait)] struct A()", &["UnknownTrait"]);
}

#[test]
fn a_type_is_not_its_own_excluded_child() {
    gives(
        "struct Tree(left [dyn]Tree)\nf<T: Clone>() {}\ng() { f<Tree>() }",
        &[],
    );
}

#[test]
fn a_written_impl_replaces_the_implicit_one_and_what_depends_on_it() {
    prints(
        &format!(
            "{POINT}Point::impl PartialEq {{\n    eq(&this, o &This) bool => this.x == o.x\n}}\npub main() {{ println(Point(x: 1, y: 2) == Point(x: 1, y: 3)) }}"
        ),
        "true\n",
    );
    gives(
        &format!(
            "{POINT}Point::impl PartialEq {{\n    eq(&this, o &This) bool => this.x == o.x\n}}\nf<T: Eq>() {{}}\ng() {{ f<Point>() }}"
        ),
        &["BoundNotMet"],
    );
}

#[test]
fn a_written_empty_impl_is_strict() {
    gives(
        "struct Reading(value f64)\nReading::impl Eq {}",
        &["CannotDerive"],
    );
    gives(&format!("{POINT}Point::impl(PartialEq, Eq) {{}}"), &[]);
}

#[test]
fn the_crate_switch_turns_them_off() {
    gives(
        &format!("#![implicit(none)]\n{POINT}f(a Point, b Point) bool => a == b"),
        &["NotYetSupported"],
    );
    gives(
        "#![implicit(crate)]\nstruct A()",
        &["UnknownImplicitArgument"],
    );
}

#[test]
fn only_std_marks_a_trait_implicit() {
    gives("#[implicit] trait Loggable {}", &["ImplicitOutsideStd"]);
    gives(
        "#[implicit(union)] trait Loggable {}",
        &["ImplicitOutsideStd", "UnknownImplicitArgument"],
    );
}

#[test]
fn a_debug_attribute_that_does_nothing_is_reported() {
    gives(
        "#[no(Debug)] struct Pin(#[debug(\"***\")] code int)",
        &["UnusedDebugAttribute"],
    );
    gives(
        "struct Pin(#[skip(Debug)] #[debug(\"***\")] code int)",
        &["UnusedDebugAttribute"],
    );
    gives(
        "#[debug(\"a pin\")] struct Pin(code int)\nPin::impl Debug {\n    debug(&this, f &mut Formatter&) Res<none, FmtError> => f.write(\"pin\")\n}",
        &["UnusedDebugAttribute"],
    );
}

// the replaced text is not written by the generated `Debug` yet: better no `Debug` than the secret
#[test]
fn a_type_with_a_debug_attribute_has_no_implicit_debug_yet() {
    gives(
        "struct Key(#[debug(\"***\")] key int)\nf<T: Debug>() {}\ng() { f<Key>() }",
        &["BoundNotMet"],
    );
}

#[test]
fn hash_is_a_trait_of_what_is_eq() {
    gives("#[no(Eq)] struct A()\nA::impl Hash {}", &["BoundNotMet"]);
}

/// Decided 2026-12-29: in the generated `PartialEq` a `&T` child compares what it refers to, while `&T` itself
/// still has no trait but `Display` and `Debug` (O163).
#[test]
fn a_reference_child_is_compared_by_what_it_refers_to() {
    prints(
        "enum Token&(Ident(&str), Number(&int), End)
struct Named&(name &str)
pub main() {
    one := 1
    other := 1
    a := Token.Ident(\"x\")
    n := Token.Number(&one)
    println(a == .Ident(\"x\"))
    println(a != .Ident(\"y\"))
    println(a == .End)
    println(n == .Number(&other))
    println(Named(name: \"a\") == Named(name: \"b\"))
    println((1, \"x\") == (1, \"x\"))
}",
        "true\ntrue\nfalse\ntrue\nfalse\ntrue\n",
    );
}

#[test]
fn a_reference_itself_has_no_equality_for_a_bound() {
    assert_faults(
        "same<T: PartialEq>(a T, b T) {}\nf(a &int) { same(a, a) }",
        &[TypeFaultTag::BoundNotMet],
    );
}

#[test]
fn a_distinct_type_compares_and_orders_as_what_it_is_made_of() {
    prints(
        "type Id := distinct u32\npub main() {\n    a := Id.(1)\n    b := Id.(2)\n    println(a == a)\n    println(a == b)\n    println(a != b)\n    println(a < b)\n    println(b <= a)\n}",
        "true\nfalse\ntrue\ntrue\nfalse\n",
    );
}

#[test]
fn an_order_that_is_asked_for_compares_the_fields_in_turn() {
    prints(
        "struct Span(start int, end int)\nSpan::impl(PartialOrd, Ord) {}\npub main() {\n    a := Span(start: 1, end: 9)\n    b := Span(start: 2, end: 3)\n    c := Span(start: 1, end: 10)\n    println(a < b)\n    println(c < a)\n    println(a >= a)\n}",
        "true\nfalse\ntrue\n",
    );
}

#[test]
fn a_struct_that_holds_an_array_is_eq() {
    prints(
        "struct Held(items [dyn]int)\nsame<T: Eq>(a &T, b &T) bool => a == b\npub main() {\n    a := Held(items: [dyn]int.[1])\n    b := Held(items: [dyn]int.[2])\n    println(same(&a, &a))\n    println(same(&a, &b))\n}",
        "true\nfalse\n",
    );
}
