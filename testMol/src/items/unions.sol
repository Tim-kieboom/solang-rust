//! Unions (GRAMMAR 2.7): unit, tuple and struct-like variants.

pub union Shape(
    Empty,
    Circle(int),
    Rect{w int, h int},
)::{
    area(&this) int => 0
}

// a trailing comma is optional on one line
union Compact(Empty, Circle(int,), Rect{w int, h int,})
union Plain(Empty, Circle(int), Rect{w int, h int})

// generics, several payloads and nested types
pub union Tree<T>(
    Leaf(T),
    Node(Arc<Tree<T>>, Arc<Tree<T>>),
    Labeled{name str, child ?Arc<Tree<T>>},
)

union Token(
    Number(int, str),
    Symbol(Symbol),
    Pair{first (int, int), second [dyn]int},
)
