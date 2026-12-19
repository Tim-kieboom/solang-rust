//! Functions (GRAMMAR 2.2): bodies, parameters, defaults, generics, bounds and modifiers.

// block body, expression body and a tail expression
pub addBlock(a int, b int) int { return a + b }
addExpression(a int, b int) int => a + b
addTail(a int, b int) int { a + b }

// no return type means `none`
pub greet(name str, loud bool = false) { print(name) }
pub scaled(value int, by int = 2) int => value * by
fill(mut buffer [dyn]u8, count uint) [dyn]u8 {
    buffer.push(0)
    buffer
}

// a long signature: trailing comma, required before optional
longSignature(
    first int,
    second int = 2,
    third int = 3,
) int => first + second + third

// modifiers: `const`, and `mut` (the default: parses, then warns)
const doubled(a int) int => a * 2
mut mutableByDefault(a int) int => a

// visibility
pub visibleToEveryone() int => 1
pub(crate) visibleToTheCrate() int => 1
pub(this) visibleToThePackage() int => 1
pub(crate) const visibleConst(a int, b int) int => a + b

// generics, bounds and where clauses
identity<T>(value T) T => value
displayed<T: Display + Clone>(value T) T => value
whereClause<T>(value T) T where T: Display => value
whereOnNextLine<T>(value T) T
where T: Copy {
    value
}
manyBounds<T: Display, U: Clone + Debug>(a T, b U) T where U: Copy, T: Clone => a
withDefaultType<T = none>(value T) T => value
withConstGeneric<const N uint>(items [N]int) uint => N

// function types as bounds
apply<F: Fn(int) int>(function F, value int) int => function(value)
applyMut<F: FnMut(&mut int)>(function F, value &mut int) { function(value) }
applyOnce<F: FnOnce() int>(function F) int => function()

// `impl Trait` in parameter and return position
openPath(path impl Into<Path>) Res<File> => File.open(path.into())
evens(count uint) impl Iterator<Item = uint> => (0..count).filter(Fn{it % 2 == 0})

// a function is also a value
passAround() => apply(identityInt, 1)
identityInt(value int) int => value

pub main() {
    greet("sol")
}
