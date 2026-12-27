//! A function whose `const` statements go by a type parameter is checked for each set of types it is used
//! with (pipeline plan, "Comptime versus generic checking").

use super::const_statements::gives;
use super::mono::faults;
use super::printing::prints;
use mono::MonoFaultTag;

#[test]
fn a_const_if_on_a_type_parameter_keeps_a_branch_for_each_instance() {
    prints(
        "size<T>() &'static str => const if sizeOf<T>() > 4 { \"big\" } else { \"small\" }\npub main() {\n    println(size<u8>())\n    println(size<u64>())\n    println(size<u8>())\n}",
        "small\nbig\nsmall\n",
    );
}

#[test]
fn reflection_on_a_type_parameter() {
    prints(
        "struct P(x int, y str)\nenum E (A, B)\ndescribe<T>() {\n    println(T.type.name())\n    const if T.type.isEnum() {\n        const for v in T.type.variants() { println(v.name) }\n    } else {\n        const for f in T.type.fields() { println(f.name) }\n    }\n}\npub main() {\n    describe<P>()\n    describe<E>()\n}",
        "P\nx\ny\nE\nA\nB\n",
    );
}

#[test]
fn this_in_a_default_of_a_trait_is_the_implementing_type() {
    prints(
        "struct P(x int)\nstruct Q(y int)\ntrait Named {\n    named(&this) &'static str => This.type.name()\n}\nP::impl Named {}\nQ::impl Named {}\npub main() {\n    println(P(x: 1).named())\n    println(Q(y: 1).named())\n}",
        "P\nQ\n",
    );
}

#[test]
fn a_generic_caller_asks_for_the_instances_it_needs() {
    prints(
        "name<T>() &'static str => T.type.name()\nboth<U>() { println(name<U>()) }\npub main() {\n    both<u8>()\n    both<bool>()\n}",
        "u8\nbool\n",
    );
}

#[test]
fn what_is_wrong_in_an_instance_is_said_when_it_is_used() {
    let template = "f<T>(t T) int => const if sizeOf<T>() > 4 { t } else { 0 }\n";
    gives(&format!("{template}pub main() {{ x := f(1u8) }}"), &[]);
    gives(
        &format!("{template}pub main() {{ x := f(1u64) }}"),
        &["MismatchedTypes"],
    );
    // nothing uses it, so there is no instance to check
    gives(&format!("{template}pub main() {{}}"), &[]);
}

#[test]
fn an_instance_is_borrow_checked() {
    gives(
        "struct S(a u8)\nf<T>(s S) { const if sizeOf<T>() > 0 { a := s\n b := s } }\npub main() { f<u8>(S(a: 1)) }",
        &["UseAfterMove"],
    );
}

#[test]
fn const_panic_rejects_the_types_that_reach_it() {
    let template = "f<T>() { const if sizeOf<T>() > 4 { constPanic(\"too big\") } }\n";
    gives(&format!("{template}pub main() {{ f<u8>() }}"), &[]);
    gives(
        &format!("{template}pub main() {{ f<u64>() }}"),
        &["ConstPanic"],
    );
}

#[test]
fn a_template_that_goes_on_to_new_instances_is_stopped() {
    let source = "struct W<T>(t T)\nf<T>() { const if sizeOf<T>() > 0 { f<W<T>>() } }\npub main() { f<u8>() }";
    assert_eq!(
        faults(source),
        [format!("{:?}", MonoFaultTag::InstantiationTooDeep)]
    );
}

#[test]
fn a_method_of_a_generic_type_may_be_a_template() {
    prints(
        "struct W<T>(t T)\nW<T>::{ inner(&this) &'static str => T.type.name() }\npub main() {\n    println(W(t: 1u8).inner())\n    println(W(t: true).inner())\n}",
        "u8\nbool\n",
    );
}

#[test]
fn a_fault_of_an_instance_marks_where_it_is_used() {
    let source =
        "f<T>(t T) int => const if sizeOf<T>() > 4 { t } else { 0 }\npub main() { x := f(1u64) }";
    let (compiler, _) = super::typeck_items::compiled(source);
    let labels: Vec<_> = compiler.faults()[0]
        .details()
        .labels()
        .iter()
        .map(|label| (label.span.start.line, &*label.message))
        .collect();
    assert!(
        labels.contains(&(2, "`f<u64>` is used here")),
        "{labels:?}\n{source}"
    );
}
