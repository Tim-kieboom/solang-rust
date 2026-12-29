// // scratch program: everything here types and lowers to MIR (see output/visualize/mir.solc)

// import std.ptr.PtrMut
// import std.mem.{malloc, realloc, free}
// import std.ffi.CSize

// startStep() int => 1
// struct Counter(count int = 0, step int = startStep())::{
    
//     get(&this) int => this.count
//     bump(&mut this, times int = startStep()) {
//         mut i := 0
//         for i < times {
//             this.count += this.step
//             i += 1
//         }
//     }
// }

// add(a int, b int = 10) int => a + b

// classify(value int) int => match value {
//     0 => 0,
//     1 | 2 => 1,
//     3..=9 => 2,
//     n if n < 0 => -1,
//     _ => 3,
// }

// firstSquareOver(bound int) int {
//     mut n := 0
//     for {
//         n += 1
//         if n % 2 == 0 { continue }
//         if n * n > bound { break n }
//     }
// }

// inRange(value int, low int, high int) bool => value >= low && value <= high

// fizzBuzz(last int) {
//     mut i := 1
//     for i <= last {
//         if i % 15 == 0 {
//             println("FizzBuzz")
//         } else if i % 3 == 0 {
//             println("Fizz")
//         } else if i % 5 == 0 {
//             println("Buzz")
//         } else {
//             println(i)
//         }
//         i += 1
//     }
// }

// gen<T>(v T) T => v

// trait Area {
//     area(&this) int
//     doubled(&this) int => this.area() * 2
// }

// trait Solid: Area {
//     volume(&this) int => this.area() * 3
// }

// // each impl gives the associated type
// trait Shrink {
//     type Small
//     shrink(&this) This.Small
// }


// struct Square(side int)::{
//     impl Solid {}
//     impl Area area(&this) int => this.side * this.side
//     impl Shrink {
//         type Small := Line
//         shrink(&this) This.Small => Line(length: this.side)
//     }
// }

// struct Line(length int)::impl Area {
//     area(&this) int => 0
//     doubled(&this) int => this.length
// }

// // a method of a bound, and of its supertrait
// measure<T: Solid>(shape &T) int => shape.doubled() + shape.volume()

// // `impl Trait` is a type parameter without a name
// twice(shape impl Area) int => shape.doubled()

// shrunk<T: Shrink>(value &T) T.Small => value.shrink()

// enum Shape(Empty, Circle(int), Rect(width int, height int))

// size(shape &Shape) int => match shape {
//     .Empty => 0,
//     .Circle(r) => *r * *r * 3,
//     .Rect(width:, height:) => *width * *height,
// }

// // `?` returns the `None` early
// half(n int) ?int => if n % 2 == 0 { .Some(n / 2) } else { .None }

// quarter(n int) ?int => Some(half(half(n)?)?)

// struct Vector(x int, y int)

// // an operator of your own type is the method of its trait
// Vector::impl Add {
//     type Output := Vector
//     add(this, right Vector) This.Output => Vector(x: this.x + right.x, y: this.y + right.y)
// }

// Vector::impl PartialEq eq(&this, other &Vector) bool => this.x == other.x && this.y == other.y

// // a `Display` of your own writes into the formatter it is given
// Vector::impl Display {
//     fmt(&this, f &mut Formatter&) Res<none, FmtError> {
//         f.write("(")?
//         this.x.fmt(f)?
//         f.write(", ")?
//         this.y.fmt(f)?
//         f.write(")")
//     }
// }

// // a trait object: the method that runs is that of the value behind it
// show(shape &dyn Area) {
//     println(shape.doubled())
// }

// // an object upcasts to a supertrait of its trait
// volumeOf(shape &dyn Solid) int {
//     show(shape)
//     shape.volume()
// }

// // a method of your own on a primitive
// int::squared(this) int => this * this

// methods() {
//     text := "héllo"
//     println(text.len())
//     println(text.isEmpty())
//     delta := -7
//     println(delta.abs().squared())
//     println(delta.max(3).min(100))
//     share := -0.5
//     println(share.abs() == 0.5)
// }

// // the largest value of whichever type is asked for
// largest<T: MaxValue>() T => T.MAX

// limits() {
//     byte u8 := largest()
//     println(byte)
//     println(i64.MIN)
//     println(u128.MAX)
// }

// // only an `unsafe` block or function may call this
// unsafe successor(value int) int => value + 1

// // writes through a pointer: making one is safe, using it is not
// overwrite(value &mut int) {
//     pointer := PtrMut.from(value)
//     unsafe { pointer.write(pointer.read() * 2) }
// }

// // memory of the heap: it is freed by hand until the language drops it
// heapSum() u32 => unsafe {
//     first := malloc(CSize.(sizeOf<u32>())).cast<u32>()
//     first.write(40)
//     both := realloc(first.cast<u8>(), CSize.(2 * sizeOf<u32>())).cast<u32>()
//     both.add(1).write(2)
//     sum := both.read() + both.add(1).read()
//     free(both.cast<u8>())
//     sum
// }

// // the growable array: `push` and `pop` are sol, in `std.collections`
// squares(count int) [dyn]int {
//     mut all := [dyn]int.()
//     mut i := 0
//     for i < count {
//         all.push(i * i)
//         i += 1
//     }
//     all
// }

// // `AutoCopy` types are copied where the others will be moved; a struct says so itself
// struct Size(width int, height int)::impl AutoCopy {}

// copyOf<T: AutoCopy>(value T) T => value

// // what is not `AutoCopy` is moved: `take` ends the ticket it is given
// struct Ticket(seat int)

// take(ticket Ticket) int => ticket.seat

// // `Drop` runs when a value that is still owned goes away, the last declared first
// struct Lamp(number int)::{
    
//     impl Drop drop(&mut this) {
//         print("off ")
//         println(this.number)
//     }
// }

// light() {
//     first := Lamp(number: 1)
//     second := Lamp(number: 2)
//     mut third := Lamp(number: 3)
//     third = Lamp(number: 4)
//     drop(first)
//     leaked := Lamp(number: 5)
//     forget(leaked)
//     println("end of the scope")
// }

// // an array drops what it holds, in index order, and then frees its memory
// hall() {
//     mut lamps := [dyn]Lamp.()
//     lamps.push(Lamp(number: 6))
//     lamps.push(Lamp(number: 7))
//     println("end of the hall")
// }

// // a view holds references: it says so once with `&`, and is written with it wherever it is a type
// struct Words&(text &str)::{
//     all(&this) &'This str => this.text
// }

// // lifetimes are left out where elision decides, and named where the result borrows from one input only
// wordsOf(text &str) Words& => Words(text:)
// firstOf(a &'a str, b &str) &'a str => a

// views() {
//     words := wordsOf("sol compiler")
//     println(words.all())
//     println(firstOf("left", "right"))
// }

// // a panic drops what is alive on its way out, here `held` and then `outer`
// seatOf(number int) int {
//     held := Lamp(number: 8)
//     if number < 0 {
//         panic("no such seat")
//     }
//     number
// }

// // the guard only looks at `lamp`: it is moved into the arm once the guard holds
// guarded(number int) {
//     match Some(Lamp(number: number)) {
//         .Some(lamp) if lamp.number > 10 => println("big"),
//         .Some(lamp) => println("small"),
//         None => println("none"),
//     }
// }

// // a borrow ends at its last use, and `push` takes `numbers` only after `len` has read it
// borrows() {
//     mut numbers := [dyn]uint.()
//     numbers.push(numbers.len())
//     first := &numbers[0]
//     println(*first)
//     numbers.push(numbers.len())
//     println(numbers[1])
// }

// // the signature says the result borrows `kept` only, so `passing` may end while it is still used
// keptOf(kept &'a int, passing &int) &'a int => kept

// outliving() {
//     kept := 1
//     mut result := &kept
//     if true {
//         passing := 2
//         result = keptOf(&kept, &passing)
//     }
//     println(*result)
// }

// // the body runs at most as often as `limit` says, and `else` when the loop wanted more
// limited() {
//     mut i := 0
//     for i < 10 limit 3 {
//         i += 1
//     } else {
//         println("gave up")
//     }
//     println(i)
//     found := for limit 10 {
//         i += 1
//         if i == 5 {
//             break i
//         }
//     } else {
//         0
//     }
//     println(found)
// }

// unwinding() {
//     outer := Lamp(number: 9)
//     println(seatOf(3))
// }

// pub main() {
//     println(1.toString())
//     fizzBuzz(15)

//     gen1 := gen(1)
//     gen2 := gen<u8>(1)
//     println("\ngen: ")
//     println(gen1 + int.(gen2))

//     mut counter := Counter(..)
//     counter.bump()
//     counter.bump(times: 3)

//     total := add(counter.get())
//     other := add(b: total, a: 1)
//     clone := Counter(count: other, ..counter)

//     kind := classify(clone.count)
//     square := firstSquareOver(total)
//     if inRange(kind, 0, 3) || square > 100 {
//         counter.count = square
//     }

//     println("\nshapes: ")
//     println(measure(&Square(side: 3)))
//     println(twice(Line(length: 7)))
//     small := shrunk(&Square(side: 5))
//     println(small.doubled())

//     println("enums: ")
//     rect := Shape.Rect(width: 4, height: 5)
//     println(size(&rect) + size(&.Circle(2)) + size(&.Empty))
//     if quarter(12) is Some(q) && rect is .Rect(width:, ..) {
//         println(q * 10 + width)
//     }
//     if quarter(6) is None {
//         println("6 has no quarter")
//     }

//     println("operators: ")
//     mut position := Vector(x: 1, y: 2)
//     position += Vector(x: 10, y: 20)
//     println(position.x * 100 + position.y)
//     if position == Vector(x: 11, y: 22) && position != Vector(x: 0, y: 0) {
//         println(max(3, 9) * 10 + min(3, 9))
//     }

//     println("printing: ")
//     print("position ")
//     println(position)
//     println(1 < 2)
//     eprintln("to the error stream")

//     println("objects: ")
//     show(&Line(length: 7))
//     println(volumeOf(&Square(side: 3)))

//     println("methods: ")
//     methods()

//     println("limits: ")
//     limits()

//     println("unsafe: ")
//     println(unsafe { successor(41) })

//     println("pointers: ")
//     mut number := 21
//     overwrite(&mut number)
//     println(number)
//     println(sizeOf<Vector>())

//     println("heap: ")
//     println(heapSum())

//     println("arrays: ")
//     mut all := squares(10)
//     println(all.len())
//     if all.pop() is Some(last) {
//         println(last)
//     }
//     println(all.len())
//     // `a[i]` reads, writes and lends an element
//     all[0] = all[2] + all[3]
//     all[1] += 100
//     println(all[0])
//     println(all[1])

//     println("auto copy: ")
//     mySize := Size(width: 3, height: 4)
//     twin := copyOf(mySize)
//     println(mySize.width * twin.height)
//     println(copyOf(7))

//     println("moves: ")
//     mut ticket := Ticket(seat: 8)
//     println(take(ticket))
//     ticket = Ticket(seat: 9)
//     println(take(ticket))

//     println("drop: ")
//     light()

//     println("array drop: ")
//     hall()
//     println("\nviews: ")
//     views()
//     println("guards: ")
//     guarded(11)
//     guarded(1)
//     println("borrows: ")
//     borrows()
//     println("outliving: ")
//     outliving()
//     println("limits: ")
//     limited()
//     println("unwinding: ")
//     unwinding()
// }

struct Info&(country &str, isMale bool)::{
    impl Debug debug(&this, f &mut Formatter&) Res<none, FmtError> {
        f.write("Info(country: ")?
        f.write(this.country)?
        f.write(", isMale: ")?
        this.isMale.debug(f)?
        f.write(")")?
        Ok(())
    }
    
    impl Display fmt(&this, f &mut Formatter&) Res<none, FmtError> {
        f.write("country: ")?
        f.write(this.country)?
        f.write(", gender: ")?
        gender := if this.isMale {
            "male"
        } else {
            "other"
        }
        f.write(gender)?
        Ok(())
    }
}

pub main() {
    // mut builder := StringBuilder.()
    // mut fmt := extern.std.fmt.Formatter.make(&mut builder)
    // "tim".debug(&mut fmt).Err{panic("err")}
    // println(str.(builder))
    len := sizeOf<int>()
    println(f"sizeOf<int> = {len}")
    
    msg ?int := Some(256)
    msg->Some{u8.lossy}.Some{println}
    println("hello world")
    name := "tim"
    age := 23
    info := Info(country: "netherlands", isMale: true)
    println(f"hello: {name}, age: {age}\n{info}\n{info:?}")
}
