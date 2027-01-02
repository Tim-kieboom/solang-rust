import (
    std.env
    std.fs.Fs
    std.cmp.Hasher
    std.cell.Cell
    std.cell.RefCell
    std.mem.sizeOf
    std.process.{Command, Process}
)

applyTwice<F: Fn(int) int>(step F, value int) int => step(step(value))

runOnce(step impl FnOnce() int) int => step()

halved(value int) int => value / 2
widen(convert impl Fn(u8) int, value u8) int => convert(value)

// a trait with a type parameter: a bound and an impl name what stands for it
trait Gives<T> { give(&this) T }
struct Lucky()
Lucky::impl Gives<int> give(&this) int => 7
taken<S: Gives<int>>(source &S) int => source.give()

// a `distinct` type compares as what it is made of, and `.copy` gives a value of its own
type Ticket := distinct u32
struct Basket(items [dyn]str)

// an `Fs` is what reaches files: a test is handed one, with its files in memory (`sol test`)
#[test]
keepsANote(fs Fs) {
    fs.write("note.txt".copy, "kept".copy).Err{panic}
    assertEq(fs.readToStr("note.txt").Err{panic}, "kept")
}

// a test has no process of its own, so it asks for the real one
#[test]
#[real(process)]
startsAProgram(process Process) {
    mut said := [dyn]str.()
    said.push("started".copy)
    echo := Command(program: "echo".copy, args: said)
    output := process.run(&echo).Err{panic}
    assertEq(output.stdout, "started\n")
}

// `const` code loops over ranges and over the items of a slice or an array
const total(numbers [&]int) int {
    mut all := 0
    for i in 0..numbers.len() {
        all += numbers[i]
    }
    for n in numbers {
        all += *n
    }
    all
}

const TWICE_TOTAL := total(&[1, 2, 3])

// the tag of an enum has the size that is written
#[repr("u16")]
enum Wide(Left, Right)

// built for tests only: a normal build does not have it
#[if(test)]
twiceTotalOf(numbers [&]int) int => total(numbers)

#[if(test)]
#[test]
countsTwice() {
    assertEq(twiceTotalOf(&[1, 2, 3]), TWICE_TOTAL)
}

// `main` is handed the `System`, whose `fs` reaches the real files
enum Symbol as &str (Add = "+", Pow = "**")

enum Chain(Link(int, *Chain), End)

chainSum(chain Chain) int {
    match chain {
        .Link(value, rest) => value + chainSum(*rest),
        .End => 0,
    }
}

pub main(sys System) {
    capped := Fn{value int =>
        if value > 10 {
            return 10
        }
        value
    }
    println(f"capped: {capped(3)} and {capped(30)}")
    next := Fn{it + 1}
    println(f"after 4 comes {next(4)}")
    mut tally := Tally(count: 0)
    tally.twice()
    tally.count += 1
    println(f"counted to {tally.count}")
    println(f"a wide tag takes {sizeOf<Wide>()} bytes")
    mut seen := Map<(int, str), uint>.()
    seen.insert((1, "one".copy), 1)
    mut hasher := Hasher.()
    "one".hash(&mut hasher)
    println(f"a pair is a key: {seen.contains(&(1, "one".copy))}, and a text has a hash: {hasher.finish() != 0}")

    mut stock := Map<str, int>.()
    stock.insert("apple".copy, 2)
    for fruit, amount in &stock {
        println(f"in stock: {amount} {fruit}")
    }
    if stock.getMut(&"apple".copy) is Some(count) {
        *count += 1
    }
    println(f"apples taken out of stock: {stock.remove(&"apple".copy).Some{it}.else{0}}, left: {stock.len()}")
    println(f"a file that is not there: {sys.fs.readToStr("nowhere") is .Err(..)}")

    println(f"a variable nobody set: {sys.env.var("SOL_SAMPLE_UNSET") is None}")
    mut said := [dyn]str.()
    said.push("started".copy)
    echo := Command(program: "echo".copy, args: said)
    match sys.process.run(&echo) {
        Ok(output) => print(f"echo exited {output.status}: {output.stdout}"),
        Err(error) => println(f"echo: {error}"),
    }

    // `*` of a slice is what it refers to
    numbers := [dyn]int.[7, 8, 9]
    view := &numbers[..]
    println(f"first behind a *: {(*view)[0]}, the rest: {(*view)[1..].len()}")
    println(f"bytes of é: {"é".bytes().len()}")

    // a `[]T` is an array of a fixed length that owns its elements
    mut sizes := []int.([dyn]int.[3, 5])
    sizes[0] = 4
    println(f"boxed: {sizes:?}, length {sizes.len()}")
    println(f"slices equal: {sizes[..] == sizes[0..1]}, {sizes[1..] != sizes[..1]}")
    println(f"word: {str.fromUtf8(&"let x".bytes()[0..3]).Some{ it }.else{ "?" }}")
    symbols := Symbol.VARIANTS
    for symbol in symbols {
        println(f"symbol {symbol}")
    }
    println(sys.fs.readToStr("/mnt/windows_fdisk/Code/rust/solang/docs/sam.txt").Err{f"could not read file"})
    
    mut basket := Basket(items: [dyn]str.["apple".copy])
    spare := basket.copy
    basket.items.push("pear".copy)
    println(f"copied {spare.items.len()} of {basket.items.len()}, first ticket {Ticket.(1) < Ticket.(2)}")
    println(f"lucky {taken(&Lucky())}")
    boxed := new([dyn]int.[20, 21])
    println(f"a box of {boxed.len()}, {env.args().toDynArray().len()} argument given")
    // what a box owns is moved out of it
    chain := Chain.Link(1, new(.Link(2, new(.End))))
    println(f"a chain that sums to {chainSum(chain)}")
    // a `&mut` to owned text can give its owner a new one
    mut languages := [dyn]str.()
    languages.push("rust".copy)
    languages[0] = "sol".copy
    println(f"renamed to {languages[0]}")

    mut map := Map<str, int>.()
    map.insert(f"hello", 1)
    println(map.get("hello")->Some{*it}.None{0})
    map.insert(f"world", 2)
    println(f"{map.keys().count()} keys that sum to {map.values().fold(0, Fn{acc, value => acc + *value})}")
    mut waiting := [dyn]int.[1, 2, 3]
    waiting.reserve(8)
    first := waiting.removeFirst()
    println(f"took {first}, then {waiting.remove(1)}, {waiting.len()} left")
    waiting.clear()
    mut emptied := Map<int, int>.()
    emptied.insert(1, 2)
    emptied.clear()
    println(f"{waiting.len()} and {emptied.len()} after clearing")
    mut tags := Set<str>.()
    tags.insert("new".copy)
    println(f"added again: {tags.insert("new".copy)}, {tags.len()} tag, {tags:?}")
    mut ranks := SortedMap<str, int>.()
    ranks.insert("pear".copy, 3)
    ranks.insert("apple".copy, 1)
    ranks.insert("fig".copy, 2)
    mut letters := SortedSet<char>.()
    for letter in "banana".chars() { letters.insert(letter) }
    println(f"in order: {ranks:?}, {letters:?}")
    visits := Cell.(0)
    visit := Fn{=> visits.set(visits.get() + 1)}
    visit()
    visit()
    println(f"visited {visits.get()} times")
    lentNames := RefCell.([dyn]str.())
    remember := Fn{name => lentNames.borrowMut().push(name)}
    remember("sol".copy)
    remember("gol".copy)
    println(f"remembered {lentNames.borrow().len()} names")
    triple := scaledBy(3)
    println(f"tripled {triple(14)}")
    mut primes := SortedSet<int>.()
    primes.insert(5)
    primes.insert(2)
    primes.insert(3)
    mut product := 1
    for prime in primes { product *= prime }
    println(f"product of the primes {product}")
    mut prices := SortedMap<str, int>.()
    prices.insert("pear".copy, 3)
    prices.insert("apple".copy, 1)
    for fruit, price in prices { println(f"{fruit} costs {price}") }
    
    print("[")
    for i in 0u8..=10 {
        print(f"{i}, ")
    }
    println("]")
    
    print("[")
    list := [dyn]u8.[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    for el in &list[2..=6] {
        print(f"{el}, ")
    }
    println("]")
    println(f"{list:?}")
    println(f"{[1, 2, 3, 4]:?}")

    double := Fn{a int => a * 2}
    println(f"{double(double(3))} {applyTwice(double, 5)} {applyTwice(Fn{it + 1}, 5)}")

    by := 10
    addBy := Fn{a int => a + by}
    // what a closure reads it borrows, `by` above too
    hello := Fn{=> map.get("hello")->Some{*it}.None{0}}
    println(f"{applyTwice(addBy, 1)} {hello()}")

    // one that changes a variable is `FnMut`, and is itself `mut` to be called
    mut calls := 0
    mut count := Fn{=> calls += 1}
    count()
    count()
    // one that moves a variable in has it to itself
    mut kept := 5
    frozen := move Fn{=> kept}
    kept = 6
    println(f"{calls} {frozen()} {kept} {runOnce(Fn{=> by})}")

    // a function name is a value, and so is a bare type: its cast
    half := halved
    println(f"{applyTwice(double, 3)} {half(8)} {widen(int., 7u8)}")

    // adaptors are lazy, consumers ask for the items
    amounts := [dyn]int.[1, 2, 3, 4]
    least := 2
    big := amounts.iter().filter(Fn{**it > least}).map(Fn{*it * 10}).fold(0, Fn{sum, it => sum + it})
    found := amounts.iter().any(Fn{*it == 3})
    println(f"{big} {found} {amounts.iter().count()}")

    mut shuffled := [dyn]int.[4, 2, 5, 1, 3]
    shuffled.sort()
    three := 3
    at := shuffled.partitionPoint(Fn{*it < three})
    steps := shuffled.windows(2).fold(0, Fn{sum, pair => sum + pair[1] - pair[0]})
    println(f"{shuffled:?} {shuffled.contains(&three)} {at} {steps}")

    squares := [dyn]int.[for i in 4 => i * i]
    doubled := [dyn]int.[for it in &squares => *it * 2]
    println(f"{squares:?} {doubled:?}")

    mut ends := [9, 7, 8]
    ends.sort()
    println(f"{ends[0]}{ends[1]}{ends[2]} {ends.contains(&7)}")

    words := [dyn]&str.["sol", "is", "here"]
    lengths [dyn]uint := words.iter().map(Fn{it.len()}).collect()
    println(f"{words.join(" ")} {lengths:?} {lengths.iter().sum()}")

    // a field and a method may share a name, and a closure in a field is called in parentheses
    meter := Meter(reading: 4, scale: Fn{=> 40})
    println(f"{meter.reading()} {(meter.scale)()}")
    println(f"{pairSize(meter.reading(), 1)}")

    // format specs: fill, alignment, width and precision, which may be expressions
    width := 8uint
    println(f"[{"sol":<6}] [{42:06}] [{3.14159:>{width}.2}] [{"text":*^8}]")

    // a limited type is made by `tryFrom` and leaves by the base cast
    showPercent(40)
    showPercent(200)

    // integers say when a result left the type, and give their bytes lowest first
    most := u8.MAX
    hundred := 100u8
    println(f"{most.checkedAdd(1) is None} {most.wrappingAdd(3)} {hundred.saturatingSub(200)} {u32.(258).toLeBytes():?}")

    println(f"twice the total is {TWICE_TOTAL}")

    // a `[dyn]T` takes a value in the middle, is copied from a slice and drained; a `b".."` is a slice of bytes
    mut queue := [dyn]int.[1, 3]
    queue.insert(1, 2)
    front [&]int := &queue
    saved := [dyn]int.(front)
    mut digits := StringBuilder.()
    for n in queue.drain(..) {
        digits.pushStr(&f"{n}")
    }
    println(f"drained {digits.build()}, {queue.len()} left, {saved:?} saved, {b"sol"[0]}")

    // `?` puts the error through the cast that `#[from]` makes
    match converted() {
        .Ok(_) => (),
        .Err(fault) => println(f"{fault.code()}"),
    }
}

type Percent := u8 limit 0..=100

showPercent(raw u8) {
    match Percent.tryFrom(raw) {
        .Some(percent) => println(f"{u8.(percent)}%"),
        .None => println(f"{raw} is no percent"),
    }
}

enum Low(Broken(int))

enum High(Wrapped(#[from] Low), Other)::{
    code(&this) int => match this {
        .Wrapped(.Broken(code)) => *code,
        .Other => 0,
    }
}

broken() Res<none, Low> => .Err(.Broken(7))

converted() Res<none, High> {
    broken()?
    Ok
}

struct Meter<F>(reading int, scale F)

Meter<F>::reading(&this) int => this.reading + 1

// `pub mut`: any code that sees the field may assign it, another crate too
struct Tally(pub mut count int)

Tally::twice(&mut this) {
    mut bump := Fn{=> this.count += 1}
    bump()
    bump()
}

// `3` takes the type of the `uint` beside it through the default `R = L`
pairSize<L, R = L>(left L, right R) uint => sizeOf<R>()

/// A closure is returned as what it can be called with.
scaledBy(factor int) impl Fn(int) int => move Fn{x => x * factor}
