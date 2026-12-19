//! Variants (GRAMMAR 5.8): construction with calls, access with `.Variant{..}` and `->Variant{..}`.

construction() {
    qualified := Shape.Circle(3)
    inferred := .Circle(3)
    unit := .Empty
    named := Shape.Rect(w: 1, h: 2)
    shorthand := Shape.Rect(w:, h: 2)
    prelude := Some(1)
    nothing := None
    success := Ok
    failure := Err(error)
    tuplePayload := Some((1, 2))
    nested := Some(Some(1))
    inList := [.Empty, .Circle(1)]
    inCall := draw(.Circle(1))
    inReturn := pick(flag)
}

pub pick(flag bool) Shape {
    if flag { return .Empty }
    return .Circle(1)
}

// access: the payload is `it`, or a name before `=>`
access() {
    unwrapped := opt.Some{it}.else{ return }
    both := res.Ok{it}.Err{0}
    chained := token.Ident{it.text}.Keyword{it.text}.else{ "?" }
    named := opt.Some{value => value + 1}.else{ 0 }
    shorthandFunction := res.Ok{it}.Err{panic}
    parsed := text.Some{parse}.else{0}
    noPayload := opt.Some{it}.None{makeDefault}
    constructor := res.Ok{str.}.Err{panic}
    mapped := res->Err{AppFault.from}
    stacked := value.A{1}.B{2}.C{3}
    inCondition := if opt.Some{true}.else{ false } { 1 } else { 2 }
}
