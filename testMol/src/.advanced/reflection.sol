//! Reflection, panics and prelude helpers (GRAMMAR 5.13, 5.30, 5.34, 5.35, 5.42).

#[track]
check(ok bool) { if !ok { panic(f"bad state at {here()}") } }

useReflection() {
    assert(x > 0, f"x was {x}")
    dbg(x)
    items [dyn]*dyn Any := [dyn]*dyn Any.[new(1), new("two")]
    for item in &items { item.downcastRef<int>().Some{ println(*item) } }
    name := This.type.name()
    embedded := embedStr("file.txt")
    bytes := embedBytes("file.bin")
}
