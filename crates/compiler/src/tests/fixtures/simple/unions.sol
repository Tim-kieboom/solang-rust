//! Tagged enums (GRAMMAR 2.7): unit, tuple and struct-like variants.

pub enum Shape(
    Empty,
    Circle(int),
    Rect(w int, h int),
)::{
    area(&this) int => 0
}

// a trailing comma is optional on one line
enum Compact(Empty, Circle(int,), Rect(w int, h int,))
enum Plain(Empty, Circle(int), Rect(w int, h int))

enum Token(
    Number(int, str),
    Symbol(Symbol),
    Pair(first (int, int), second [dyn]int),
)
