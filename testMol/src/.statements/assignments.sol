//! Assignments (GRAMMAR 4.2): every operator, and every kind of place.

assignments() {
    foo = 2
    foo += 1
    foo -= 1
    foo *= 2
    foo /= 2
    foo %= 2
    foo &= 3
    foo |= 4
    foo ^= 5
    foo <<= 2
    foo >>= 1

    // places
    object.count -= 1
    *pointer = 3
    list[0] = 1
    pair.0 = 1
    nested.0.1 = 2
    *call() = value
    get(id).field = value
    this.items[index].name = "a"
    matrix[row][column] += 1
}
