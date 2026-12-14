import (
    crate.package 
    crate.package.sub.{this, func, a as b}
)

const global := 1
if true {
    const var := 1
} else if false {
    const var2 := 1
} else {
    const var3 := 1
}

for {
    const loop := 1
}

for true {
    mut b := 1
    b = 2
}

for el in array {
    a := el
}

for i, el in array {
    index := i
}

var := true
var2 int := 1
mut var3 := 'f'
mut var4 char := 'f'
const var5 := 1
const var6 u8 := 1
mut foo = 1
foo = 2

add(a int, b int) int {return a + b}
mut add(a int, b int) int => a + b
const add(a int, b int) int => a + b
u8::max() u8 => 255
add(1, 2)

union TryResult (
    Ok(int),
    Err(str),
    NotValue(str),
)::{
    
}

// struct Data(
//     text str,
//     mut value int = 1,
//     pub condition bool = true,
// ).{
//     This.(text str) => This{text, ..}
//     This.() => This{text: str.EMPTY, ..}
  
//     value(&this) int => this.value
//     valueMut(&mut this) &mut int => &mut this.value
// }