//! Types (GRAMMAR 3): references, options, tuples, named tuples, paths and trait objects.

// the closing `>>` of nested generics is split by the parser
nested(a Map<str, List<int>>, b Map< str, int >, c Arc<Mutex<Map<str, [dyn]int>>>) {}
