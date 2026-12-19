//! Compile-time code (GRAMMAR 5.13): `const` blocks, `const if`, `const for` and `const match`.

fmt(&this, f &mut Formatter) none => const match This.type {
    .Struct(info) => { const for field in info.fields { f.write(field.name) } },
    _ => const error(f"cannot derive Debug for {This.type.name()}"),
}

generated() {
    const if This.type.isEnum() { a() } else { b() }
    const for field in This.type.fields() { f.write(field.name) }
    value := const compute()
}

arms(value Kind) str => match value {
    const for variant in info.variants { This.(variant) => variant.attrs.attr("str") }
    _ => "?",
}

const Slots := tupleOf([optionOf(int), optionOf(str)])
const MAX := 10
