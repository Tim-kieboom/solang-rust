//! Calls (GRAMMAR 5.2, 5.3): arguments, generics, comparisons and method calls.

calls() {
    add(1, 2)
    add(a: 1, b: 2)
    add(1, b: 2)
    add(a:, b:)
    add(1, b:)
    add(
        1,
        2,
    )
    nothing()
    nested(add(1, 2), add(3, 4))
}

// generic arguments are written tight; comparisons have spaces
generics() {
    parsed := parse<int>("1")
    paired := pair<int, str>(1, "a")
    picked := pick<'a, ?T>(x)
    boxed := Wrapper<int>{value: 1}
    created := List<int>.empty()
    nested := Map<str, List<int>>.empty()
    mapped := object.map<str>(helper)
    point := Point<int>{x: 1, y: 2}
    path := Std.Fs.read<str>(name)
}

comparisons() {
    first := a < b
    second := a < b && c > d
    third := f(a < b, c > (d))
    fourth := a < b || c > d
}

methods() {
    list.push(1)
    u8.maximum()
    a.b.c()
    text.trim().len()
    Parser.make(source, file)
    data.set(5)
    object
        .first()
        .second()
    value.copy.len()
}

functionsAsValues() {
    list.map(function)
    list.map(Type.method)
    orInsert(T.)
    callback := identity
}
