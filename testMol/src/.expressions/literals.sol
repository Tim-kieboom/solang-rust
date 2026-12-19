//! Literals (GRAMMAR 1.1, 5.1, 5.24): numbers in every base, suffixes, characters and strings.

numbers() {
    decimal := 42
    hex := 0xFF
    binary := 0b1010
    octal := 0o17
    million := 1_000_000
    float := 1.5
    exponent := 1.5e-3
    big := 2e9
    upper := 1.5E+3

    // suffixes
    byte := 255u8
    unsigned := 1_000u32
    signed := -128i8
    wide := 0xFF_u8
    hexSuffix := 0xFFi64
    single := 0.5f32
    double := 1.5e-3f64
    size := 10uint
    pointer := 10int

    // the lexer never negates: the parser decides by position
    negative := -1
    subtraction := a-1
    spaced := a - 1
    afterOperator := a+-1
    doubleNegative := a - -1
    negated := -a
    unary := - 1
    negativeFloat := -2.5f64
}

texts() {
    letter := 'a'
    escaped := '\n'
    quote := '\''
    unicode := 'é'
    string := "text"
    escapes := "tab\t newline\n quote\" backslash\\ unicode\u{1F600} hex\x41"
    joined := "one \
               two"
    multiline := "first
second"
    bytes := b"hi"
    byteEscapes := b"\xFF\x00"
    raw := r"C:\temp"
    rawHashes := r#"say "hi""#
    rawBytes := br"raw bytes"
    yes := true
    no := false
    nothing := ()
}

formats() {
    plain := f"hello {name}"
    debug := f"{value:?}"
    pretty := f"{value:#?}"
    width := f"{value:>8}"
    padded := f"{value:*^10.3}"
    nested := f"{value:>{width}.{precision}}"
    hex := f"{value:#06x}"
    braces := f"{{literal}} and {value}"
    inner := f"{"nested string"}"
    lazy := fstr"{value}"
}
