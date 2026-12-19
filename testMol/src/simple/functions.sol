//! Functions (GRAMMAR 2.2): bodies, parameters, defaults, generics, bounds and modifiers.

// block body, expression body and a tail expression
pub addBlock(a int, b int) int { return a + b }
addExpression(a int, b int) int => a + b
addTail(a int, b int) int { a + b }

// a long signature: trailing comma, required before optional
longSignature(
    first int,
    second int = 2,
    third int = 3,
) int => first + second + third

// visibility
pub visibleToEveryone() int => 1
pub(crate) visibleToTheCrate() int => 1
pub(this) visibleToThePackage() int => 1
pub(crate) const visibleConst(a int, b int) int => a + b

// a function is also a value
passAround() => apply(identityInt, 1)
identityInt(value int) int => value

pub main() {
    greet("sol")
}
