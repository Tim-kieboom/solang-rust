//! Types (GRAMMAR 3): references, options, tuples, named tuples, paths and trait objects.

references(a &int, b &mut int, c &str, d &mut str) {}
optional(a ?int, b ?&int, c ?&mut str, d ??int) ?int => a
tuples(a (int, str), b (id int, name str), c ((int, int), [dyn]int)) (int, int) => (1, 2)
paths(a Ast.File, b Std.Fs.Path, c This.Output) Ast.Node => a
traitObjects(shape &dyn Shape, sink &mut dyn Writer + Send, many [dyn]Arc<dyn Shape>) {}
opaque(iterator impl Iterator<Item = int> + Clone) impl Display => iterator
primitives(a none, b never, c uint, d u8, e u16, f u32, g u64, h u128) {}
primitiveSigned(a int, b i8, c i16, d i32, e i64, f i128, g f32, h f64, i bool, j char) {}
typeValue(kind type) type => kind

// the closing `>>` of nested generics is split by the parser
nested(a Map<str, List<int>>, b Map< str, int >, c Arc<Mutex<Map<str, [dyn]int>>>) {}
