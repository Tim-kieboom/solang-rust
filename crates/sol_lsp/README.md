# sol-lsp

The language server of sol. It shows what `sol check` says while you type, the type of what you hover over (the signature on the name of a
call) and goes to definitions; there is no completion.

A file is checked when a `Sol.toml` is above it. A `test_*` or `bench_*` file, or one under `tests/`, is checked
as `sol check --tests` does.

## `std`

Going to a definition in `std` opens a read-only copy of it in `~/.cache/sol-lsp/std-<hash>/` (below
`XDG_CACHE_HOME` when that is set). The copy is of the `std` inside the server, a folder for each version of it;
old folders can be removed. Hover and go to definition work in those files once the server has checked a project.

## Install

```bash
cargo install --path crates/sol_lsp
```

```bash nix
nix develop --command cargo install --path crates/sol_lsp --root ~/.local
```

## trcode(`~/.config/trcode/settings.json`)
```json
"sol": {
    "command": "sol-lsp",
    "extensions": ["sol", "gol"],
    "root_files": ["Sol.toml"]
}
```

## Helix (`languages.toml`)

```toml
[language-server.sol-lsp]
command = "sol-lsp"

[[language]]
name = "sol"
scope = "source.sol"
file-types = ["sol", "gol"]
roots = ["Sol.toml"]
language-servers = ["sol-lsp"]
```

## Neovim 0.11

```lua
vim.filetype.add({ extension = { sol = "sol", gol = "sol" } })
vim.lsp.config["sol"] = { cmd = { "sol-lsp" }, filetypes = { "sol" }, root_markers = { "Sol.toml" } }
vim.lsp.enable("sol")
```

VS Code needs an extension to start a language server; there is none yet. Its built-in `sol` filetype may also
belong to Solidity, if you have an extension for that installed.
