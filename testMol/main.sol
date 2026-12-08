import (
    crate.package 
    crate.package.sub.{this, func, a as b}
)
 
// const global := Lazy.(runtime)

// var := true
// var2 int := 1
// mut var3 := 'f'
// mut var4 char := 'f'
// const var5 := 1
// const var6 u8 := 1

// mut foo = 1
// foo = 2
// add(a int, b int) int {return a + b}
// add(1, 2)
/////

// struct Data(
//     text str,
//     mut value int = 1,
//     pub condition bool = true,
// ).{
//     This.(text str) => This{text, ...}
//     This.() => This{text: str.EMPTY, ...}
  
//     value(&this) int => this.value
//     valueMut(&mut this) &mut int => &mut this.value
// }