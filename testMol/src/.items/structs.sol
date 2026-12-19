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

// bounds and default types on the type parameters
struct Sorted<T: Ord + Clone>(items [dyn]T)
struct Defaulted<T = int, const N uint>(slots [N]T)

// one line, trailing comma optional
struct Line(from Point, to Point,)

// a field type of every kind
struct Fields(
    tuple (int, str),
    named (id int, name str),
    optional ?int,
    reference &str,
    list [dyn]int,
    fixed [3]int,
    callback Fn(int) int,
)

pub(crate) struct Visible(pub a int, pub(this) b int, pub(crate) c int)
