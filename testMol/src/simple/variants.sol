//! Variants (GRAMMAR 5.8): construction with calls, access with `.Variant{..}` and `->Variant{..}`.

construction() {
    qualified := Shape.Circle(3)
    named := Shape.Rect(w: 1, h: 2)
    prelude := Some(1)
    nothing := None
    success := Ok
    failure := Err(error)
    nested := Some(Some(1))
    inReturn := pick(flag)
}
