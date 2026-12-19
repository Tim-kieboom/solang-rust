//! Structs (GRAMMAR 2.6): fields with defaults, visibility, write visibility and attached methods.

struct Point(x int, y int)

pub struct Data<T>(
    text str,
    mut(crate) value int = 1,
    pub condition bool = true,
    pub mut(this) shared T,
    pub(crate) mut(crate) both int = 0,
)::{
    value(&this) int => this.value
    set(&mut this, value int) {
        this.value = value
    }
}

// one line, trailing comma optional
struct Line(from Point, to Point,)

pub(crate) struct Visible(pub a int, pub(this) b int, pub(crate) c int)
