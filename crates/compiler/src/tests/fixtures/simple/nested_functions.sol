//! Nested functions (GRAMMAR 4.5): items are statements; visibility is not allowed on them.

pub outer() int {
    inner(x int) int => x * 2
    const innerConst(x int) int => x + 1
    withBlock(x int) int {
        deeper(y int) int => y - 1
        deeper(x)
    }
    generic<T>(value T) T => value
    inner(21) + innerConst(1) + withBlock(2)
}

alsoOuter() {
    helper() {}
    helper()
}

// declarations and items in one block
mixed() int {
    start := 1
    step(value int) int => value + start
    step(2)
}
