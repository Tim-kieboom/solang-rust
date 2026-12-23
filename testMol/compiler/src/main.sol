// A scratch package for trying the compiler: edit it freely (unlike `sol`, `tally` and `gol`).
// Run it with `cargo run -- compiler`; printouts and `faults.log` land in `testMol/compiler/output/`.

add(a int, b int) int => a + b

pub main() {
    preludeFunction := max(1, 2)
    total := add(1, 2)
    pair := (total, 4)
}
