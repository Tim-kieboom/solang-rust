//! Closures (GRAMMAR 5.10): one `Fn { .. }` form, with an implicit `it` or named parameters.

closures() {
    implicit := list.iter().map(Fn{it * 2})
    named := Fn{x => x + 1}
    several := list.fold(0, Fn{acc, x => acc + x})
    destructured := entries.iter().map(Fn{(i, _) => i.index()})
    ignored := Fn{_ => 0}
    typed := Fn{a int, b int => a + b}
    noParameters := make(Fn{=> 1})
    simple := Fn{it + 1}
    block := Fn{x =>
        doubled := x * 2
        doubled + 1
    }
    nested := Fn{x => list.map(Fn{it + x})}
    patterns := Fn{{id, name} => id}
    returning := Fn{x => return x}
    capture := move Fn{=> count}
    inVariant := opt.Some{value => value + 1}.else{ 0 }
    assigned := handler(Fn{=> flag = true})
}
