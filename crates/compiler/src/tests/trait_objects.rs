//! Trait objects (GRAMMAR 5.18): `&dyn Trait`, the coercions to it and dynamic dispatch.

use faults::Faultable;
use interpreter::Value;
use typeck::TypeFaultTag;

use super::interpreter::returns;
use crate::{CompileFault, Compiler, MemoryFileSystem, Mode};

const SHAPES: &str = "\
trait Shape {
    area(&this) int
    name(&this) int => 7
}
struct Square(side int)
Square::impl Shape area(&this) int => this.side * this.side
struct Line(length int)
Line::impl Shape {
    area(&this) int => 0
    name(&this) int => this.length
}
draw(shape &dyn Shape) int => shape.area() * 100 + shape.name()
";

fn shapes(rest: &str) -> String {
    format!("{SHAPES}{rest}")
}

#[test]
fn a_call_through_an_object_runs_the_method_of_the_value() {
    returns(
        &shapes("f() int => draw(&Square(side: 3)) * 10000 + draw(&Line(length: 5))"),
        Value::Int(907 * 10000 + 5),
    );
}

#[test]
fn a_declaration_with_a_type_coerces() {
    returns(
        &shapes(
            "f() int {\n    square := Square(side: 2)\n    shape &dyn Shape := &square\n    shape.area()\n}",
        ),
        Value::Int(4),
    );
}

#[test]
fn a_return_coerces() {
    returns(
        &shapes(
            "same(square &Square) &dyn Shape => square\n\
             other(square &Square) &dyn Shape { return square }\n\
             f() int {\n    square := Square(side: 3)\n    same(&square).area() * 10 + other(&square).area()\n}",
        ),
        Value::Int(99),
    );
}

#[test]
fn a_mutable_object_changes_its_value() {
    returns(
        "trait Count { add(&mut this) }\n\
         struct Counter(n int)\n\
         Counter::impl Count add(&mut this) { this.n += 1 }\n\
         twice(counter &mut dyn Count) {\n    counter.add()\n    counter.add()\n}\n\
         f() int {\n    mut counter := Counter(n: 5)\n    twice(&mut counter)\n    counter.n\n}",
        Value::Int(7),
    );
}

#[test]
fn a_generic_passes_its_value_on_as_an_object() {
    returns(
        &shapes("show<T: Shape>(value &T) int => draw(value)\nf() int => show(&Square(side: 2))"),
        Value::Int(407),
    );
}

#[test]
fn an_unsized_type_parameter_takes_an_object() {
    returns(
        &shapes(
            "once<T: Shape + ?Sized>(value &T) int => value.area()\n\
             g(shape &dyn Shape) int => once(shape)\n\
             f() int => g(&Square(side: 3))",
        ),
        Value::Int(9),
    );
}

const NAMED: &str = "\
trait Named {
    id(&this) int
}
trait Animal: Named {
    legs(&this) int
    both(&this) int => this.id() * 10 + this.legs()
}
struct Dog(tag int)
Dog::impl Named id(&this) int => this.tag
Dog::impl Animal legs(&this) int => 4
";

#[test]
fn an_object_has_the_methods_of_its_supertraits() {
    returns(
        &format!(
            "{NAMED}g(dog &dyn Animal) int => dog.both() * 100 + dog.id()\nf() int => g(&Dog(tag: 3))"
        ),
        Value::Int(3403),
    );
}

#[test]
fn an_object_upcasts_to_a_supertrait() {
    returns(
        &format!(
            "{NAMED}id(named &dyn Named) int => named.id()\n\
             up(animal &dyn Animal) int => id(animal)\n\
             f() int => up(&Dog(tag: 8))"
        ),
        Value::Int(8),
    );
}

#[test]
fn an_object_fixes_the_associated_types() {
    returns(
        "trait Source {\n    type Item\n    first(&this) This.Item\n}\n\
         struct Ten(n int)\n\
         Ten::impl Source {\n    type Item := int\n    first(&this) This.Item => this.n\n}\n\
         take(source &dyn Source<Item = int>) int => source.first() + 1\n\
         f() int => take(&Ten(n: 10))",
        Value::Int(11),
    );
}

#[test]
fn a_method_out_of_the_object_stays_on_the_type() {
    returns(
        "trait Keep {\n    get(&this) int\n    into(this) int where This: Sized => this.get()\n}\n\
         struct One(n int)\n\
         One::impl Keep get(&this) int => this.n\n\
         g(keep &dyn Keep) int => keep.get()\n\
         f() int => g(&One(n: 2)) * 10 + One(n: 3).into()",
        Value::Int(23),
    );
}

/// The tags of the type faults of a program.
fn faults(source: &str) -> Vec<TypeFaultTag> {
    let mut file_system = MemoryFileSystem::new();
    file_system.file(super::root_file(source), source);
    let mut compiler = Compiler::new(Mode::Normal);
    compiler.load_standard().expect("std");
    compiler
        .compile_crate_with("app", "<crate>", &file_system)
        .expect("compiled");
    compiler
        .faults()
        .iter()
        .map(|fault| match fault {
            CompileFault::Type(fault) => fault.kind().tag(),
            other => panic!("{other:?}\n{source}"),
        })
        .collect()
}

#[test]
fn a_method_out_of_the_object_is_not_called_through_it() {
    for method in [
        "out(&this) int where This: Sized => 1",
        "out<T>(&this, value T) int => 1",
        "out() int => 1",
    ] {
        let source = format!("trait Keep {{\n    {method}\n}}\ng(keep &dyn Keep) {{ keep.out() }}");
        assert_eq!(
            faults(&source),
            [TypeFaultTag::NotCallableOnDyn],
            "{method}"
        );
    }
}

#[test]
fn an_object_has_to_fix_the_associated_types() {
    assert_eq!(
        faults("trait Source {\n    type Item\n}\nf(source &dyn Source) {}"),
        [TypeFaultTag::UnspecifiedAssocType]
    );
}

#[test]
fn this_taken_by_value_needs_to_be_sized() {
    for method in ["take(this)", "take(mut this)"] {
        let source = format!("trait Keep {{\n    {method}\n}}");
        assert_eq!(faults(&source), [TypeFaultTag::UnsizedByValue], "{method}");
        let source = format!("trait Keep {{\n    {method} where This: Sized\n}}");
        assert_eq!(faults(&source), Vec::<TypeFaultTag>::new(), "{method}");
    }
}

#[test]
fn a_method_out_of_the_object_anyway_needs_no_bound() {
    // O180: no receiver, type parameters, or `This` beyond the receiver
    for method in [
        "make() This",
        "put(&this, other This)",
        "find(&this) ?This",
        "swap(this, other This)",
        "pick<T>(this, other T)",
        "put(&this, other &This) &This",
    ] {
        let source = format!("trait Keep {{\n    {method}\n}}\nf(a &dyn Keep) {{}}");
        assert_eq!(faults(&source), Vec::<TypeFaultTag>::new(), "{method}");
    }
}

#[test]
fn a_method_that_names_this_is_not_in_the_object() {
    let keep = "trait Keep {\n    same(&this, other &This) bool\n    id(&this) int\n}\n";
    assert_eq!(
        faults(&format!("{keep}f(a &dyn Keep) bool => a.same(a)")),
        [TypeFaultTag::NotCallableOnDyn]
    );
    assert_eq!(
        faults(&format!("{keep}f(a &dyn Keep) int => a.id()")),
        Vec::<TypeFaultTag>::new()
    );
}

#[test]
fn an_object_lives_behind_a_pointer() {
    assert_eq!(
        faults("trait Shape {}\nf(shape dyn Shape) {}"),
        [TypeFaultTag::UnsizedValue]
    );
}

#[test]
fn only_a_type_with_the_impl_becomes_an_object() {
    assert_eq!(
        faults("trait Shape {}\nstruct One(n int)\ng(shape &dyn Shape) {}\nf() { g(&One(n: 1)) }"),
        [TypeFaultTag::BoundNotMet]
    );
}

#[test]
fn a_trait_with_such_methods_is_still_called_through_an_object() {
    returns(
        "trait Keep {\n    make() This\n    same(&this) ?This\n    id(&this) int\n}\nstruct P(x int)\nP::impl Keep {\n    make() P => P(x: 0)\n    same(&this) ?P => .None\n    id(&this) int => this.x\n}\nf() int {\n    p := P(x: 3)\n    o &dyn Keep := &p\n    o.id()\n}",
        Value::Int(3),
    );
}
