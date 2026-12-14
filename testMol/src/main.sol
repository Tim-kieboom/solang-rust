import (
    crate.package
    crate.package.sub.{this, func, a as b}
)

// globals are always `const`
const global := 1
pub const NAME str := "main"

// struct with defaults, visibility and a method block
pub struct Data<T>(
    text str,
    mut(crate) value int = 1,
    pub condition bool = true,
)::{
    value(&this) int => this.value
    set(&mut this, value int) {
        this.value = value
    }
}

union Shape(
    Empty,
    Circle(int),
    Rect{w int, h int},
)::{
    area(&this) int => 0
}

Data::{
    This.(text str) => This{text, ..}
    This.() => This{text: "", ..}
}

enum Color as u8 (Red = 1, Green, Blue = 4)

trait Describe {
    name(&this) str
    describe(&this) str => "no description"
}

// plain functions, generics and defaults
add(a int, b int) int => a + b
const double(a int) int => a * 2
scale<T: Clone + Debug>(v T, by int = 2) T where T: Display {
    return v
}

// methods
u8::max() u8 => 255
Data::reset(&mut this) {
    this.value = 0
}

main() {
    // declarations
    var := true
    var2 int := 1
    mut var3 := 'f'
    mut var4 char := 'f'
    const var5 := 1
    const var6 u8 := 1
    mut count := 0
    (a, mut b) := pair
    _ := add(1, 2)

    // assignments
    count = 2
    count += 1
    count -= 1
    count *= 2
    data.value = 3
    list[0] = 4

    // operators, ranges, postfix
    sum := 1 + 2 * 3 - 4 / 2 % 3
    power := 2 ** 3 ** 2
    root := 2 </ 4 == 2
    ok := a < b && b <= c || !d
    bits := a & b | c ^ d << 1 >> 2
    negative := -5
    first := list[0]
    slice := list[1..3]
    open := list[2..]
    checked := read()?
    copied := data.copy
    neg := -(a + b)
    ref := &data
    refmut := &mut data
    value := *ref

    // literals
    numbers := [1, 2, 3]
    nested := [[1, 2], [3]]
    pair2 := .(1, "a")
    named := .{id: 1, name: "a"}
    data := Data{text, value: 2, ..}
    defaults := Data{..}
    point := Point{x: 1, y: 2}
    length := [1, 2, 3].len()
    got := Data{text}.value()

    // number literals, tuple fields and casts on generic types
    hex := 0xFF
    binary := 0b1010
    octal := 0o17
    million := 1_000_000
    small := 1.5e-3
    first_field := pair2.0
    second_field := pair2.1
    list_cast := List<int>.(numbers)
    count <<= 2
    count >>= 1

    // calls and methods
    parsed := parse<int>("1")
    paired := pair<int, str>(1, "a")
    boxed := Wrapper<int>{value: 1}
    mapped := obj.map<str>(helper)
    add(1, 2)
    add(b: 2, a: 1)
    data.set(5)
    text.trim().len()
    converted := int.('a')
    default := u8.()

    // control flow
    if true {
        const inner := 1
    } else if false {
        const inner2 := 1
    } else {
        const inner3 := 1
    }

    larger := if a > b { a } else { b }

    for {
        count += 1
    }

    for running {
        count -= 1
    }

    for el in array {
        a := el
    }

    for i, el in array {
        index := i
    }

    for mut el in array {
        el += 1
    }

    for i in 0..10 {
        count += i
    }

    for _ in 0..=3 {
        count += 1
    }

    for (key, value) in pairs {
        count += 1
    }

    // match with guards, ranges, or-patterns and tuples
    label := match count {
        0 => 10,
        1 | 2 => 20,
        3..=9 => 30,
        n if n > 100 => 40,
        -1 => 50,
        _ => 60,
    }

    for el in array {
        match el {
            0 => continue,
            1 => break,
            2 => return,
            _ => add(el, 1),
        }
    }

    match pair {
        (0, _) => a(),
        (x, 1..5) => b(x),
        _ => c(),
    }

    // nested functions
    helper(x int) int => x + 1
    add(helper(1), 2)

    return
}
