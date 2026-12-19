//! Array constructors and generators (GRAMMAR 5.7): `new`, element casts and `[for ..]`.

constructors() {
    pointer *int := new(1)
    owned []int := new[1, 2, 3]
    growable [dyn]int := new dyn[1, 2, 3]
    cast := [u8: 1, 2, 3]
    arrayCast := List<int>.[1, 2, 3]
    shared := Arc<[..]u8>.[1, 2, 3]
    boxed := Box<[..]u8>.[1, 2]
}

generators() {
    count := u8.[for 3 => 0]
    indexed := List.[for i in runtimeNumber => i]
    mapped := List.[for el in list => f(el)]
    pairs := List.[for i, el in list => (i, el)]
    pieces := new dyn[for line.split(",")]
    shorthand := [for 4]
    typed []int := [for i in n => i]
    chars := [dyn]char.[for c in source.chars() => c]
    filtered := [for xs.iter().filter(Fn{it > 0})]
}
