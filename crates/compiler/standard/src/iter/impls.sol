// The ranges of the integers are iterators.

Range<u8>::impl const Iterator {
    type Item := u8
    next(&mut this) ?u8 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u8>::impl const Iterator {
    type Item := u8
    next(&mut this) ?u8 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u16>::impl const Iterator {
    type Item := u16
    next(&mut this) ?u16 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u16>::impl const Iterator {
    type Item := u16
    next(&mut this) ?u16 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u32>::impl const Iterator {
    type Item := u32
    next(&mut this) ?u32 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u32>::impl const Iterator {
    type Item := u32
    next(&mut this) ?u32 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u64>::impl const Iterator {
    type Item := u64
    next(&mut this) ?u64 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u64>::impl const Iterator {
    type Item := u64
    next(&mut this) ?u64 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<u128>::impl const Iterator {
    type Item := u128
    next(&mut this) ?u128 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<u128>::impl const Iterator {
    type Item := u128
    next(&mut this) ?u128 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<uint>::impl const Iterator {
    type Item := uint
    next(&mut this) ?uint {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<uint>::impl const Iterator {
    type Item := uint
    next(&mut this) ?uint {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i8>::impl const Iterator {
    type Item := i8
    next(&mut this) ?i8 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i8>::impl const Iterator {
    type Item := i8
    next(&mut this) ?i8 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i16>::impl const Iterator {
    type Item := i16
    next(&mut this) ?i16 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i16>::impl const Iterator {
    type Item := i16
    next(&mut this) ?i16 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i32>::impl const Iterator {
    type Item := i32
    next(&mut this) ?i32 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i32>::impl const Iterator {
    type Item := i32
    next(&mut this) ?i32 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i64>::impl const Iterator {
    type Item := i64
    next(&mut this) ?i64 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i64>::impl const Iterator {
    type Item := i64
    next(&mut this) ?i64 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<i128>::impl const Iterator {
    type Item := i128
    next(&mut this) ?i128 {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<i128>::impl const Iterator {
    type Item := i128
    next(&mut this) ?i128 {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

Range<int>::impl const Iterator {
    type Item := int
    next(&mut this) ?int {
        if this.start >= this.end { return .None }
        value := this.start
        this.start += 1
        Some(value)
    }
}

RangeInclusive<int>::impl const Iterator {
    type Item := int
    next(&mut this) ?int {
        if this.done || this.start > this.end { return .None }
        value := this.start
        if value == this.end { this.done = true } else { this.start += 1 }
        Some(value)
    }
}

// the numbers, which `sum` adds up
int::impl Summand {
    addTo(&this, total int) int => total + *this
}
i8::impl Summand {
    addTo(&this, total i8) i8 => total + *this
}
i16::impl Summand {
    addTo(&this, total i16) i16 => total + *this
}
i32::impl Summand {
    addTo(&this, total i32) i32 => total + *this
}
i64::impl Summand {
    addTo(&this, total i64) i64 => total + *this
}
i128::impl Summand {
    addTo(&this, total i128) i128 => total + *this
}
uint::impl Summand {
    addTo(&this, total uint) uint => total + *this
}
u8::impl Summand {
    addTo(&this, total u8) u8 => total + *this
}
u16::impl Summand {
    addTo(&this, total u16) u16 => total + *this
}
u32::impl Summand {
    addTo(&this, total u32) u32 => total + *this
}
u64::impl Summand {
    addTo(&this, total u64) u64 => total + *this
}
u128::impl Summand {
    addTo(&this, total u128) u128 => total + *this
}
f32::impl Summand {
    addTo(&this, total f32) f32 => total + *this
}
f64::impl Summand {
    addTo(&this, total f64) f64 => total + *this
}
