//! Function types and bounds (GRAMMAR 3.2): `Fn`, `FnMut` and `FnOnce`, no `->`.

parameters(
    plain Fn(int, int) bool,
    nothing Fn(),
    returning Fn() int,
    mutating FnMut(&T) bool,
    consuming FnOnce(&mut T),
    nested Fn(Fn(int) int) Fn(int) int,
) {}

bounds<F: Fn(int) int, G: FnMut(&T) bool>(a F, b G) {}
orInsertWith<'a, T, F: FnOnce() T>(slot &'a mut ?T, default F) &'a mut T => todo()
andModify<T, F: FnOnce(&mut T)>(value T, function F) T => todo()
whereFunction<F>(function F) where F: FnMut(&T) bool {}
returnsFunction() Fn(int) int => Fn{it + 1}
