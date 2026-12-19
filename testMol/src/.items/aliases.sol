//! Type declarations (GRAMMAR 2.10): aliases and `distinct` types.

type Id := uint
type Name := &str
type Pair<A, B> := (A, B)
type Row<const N uint> := [N]int
type Callback := Fn(int) int
pub type Meter := distinct f64
pub(this) type Outcome<T = none> := Res<T, Fault>
pub(crate) type Text := distinct []u8
pub type Builder := distinct [dyn]u8
type Lookup<'a, K, V> := &'a Map<K, V>
