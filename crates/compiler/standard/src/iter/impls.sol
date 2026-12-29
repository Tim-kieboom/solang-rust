// The ranges of the integers are iterators.

Range<u8>::impl Iterator {
    type Item := u8
    next(&mut this) ?u8 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u8>::impl Iterator {
    type Item := u8
    next(&mut this) ?u8 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u16>::impl Iterator {
    type Item := u16
    next(&mut this) ?u16 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u16>::impl Iterator {
    type Item := u16
    next(&mut this) ?u16 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u32>::impl Iterator {
    type Item := u32
    next(&mut this) ?u32 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u32>::impl Iterator {
    type Item := u32
    next(&mut this) ?u32 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u64>::impl Iterator {
    type Item := u64
    next(&mut this) ?u64 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u64>::impl Iterator {
    type Item := u64
    next(&mut this) ?u64 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u128>::impl Iterator {
    type Item := u128
    next(&mut this) ?u128 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u128>::impl Iterator {
    type Item := u128
    next(&mut this) ?u128 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<uint>::impl Iterator {
    type Item := uint
    next(&mut this) ?uint {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<uint>::impl Iterator {
    type Item := uint
    next(&mut this) ?uint {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i8>::impl Iterator {
    type Item := i8
    next(&mut this) ?i8 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i8>::impl Iterator {
    type Item := i8
    next(&mut this) ?i8 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i16>::impl Iterator {
    type Item := i16
    next(&mut this) ?i16 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i16>::impl Iterator {
    type Item := i16
    next(&mut this) ?i16 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i32>::impl Iterator {
    type Item := i32
    next(&mut this) ?i32 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i32>::impl Iterator {
    type Item := i32
    next(&mut this) ?i32 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i64>::impl Iterator {
    type Item := i64
    next(&mut this) ?i64 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i64>::impl Iterator {
    type Item := i64
    next(&mut this) ?i64 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i128>::impl Iterator {
    type Item := i128
    next(&mut this) ?i128 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i128>::impl Iterator {
    type Item := i128
    next(&mut this) ?i128 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<int>::impl Iterator {
    type Item := int
    next(&mut this) ?int {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<int>::impl Iterator {
    type Item := int
    next(&mut this) ?int {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}
