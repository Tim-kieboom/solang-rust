# The benchmark corpus

Sol programs that only the benchmarks read (docs/TODO.md, "Benchmarks"); the samples are in `testSolang/`.

- `generated/` holds the generated shapes, one for each known way the compiler grows faster than its input, each at
  the sizes n, 2n and 4n. `cargo run --release -p bench -- generate` writes it; it is not committed.
- `std`, `testSolang/sol` (the calc sample) and `testSolang/compiler` are read where they are.

The shapes and their n are in `crates/bench/src/corpus.rs`.
