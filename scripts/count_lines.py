#!/usr/bin/env python3
"""Count the lines of Rust in a Cargo workspace,
split into code that runs and unit tests.

What counts as test code:
  - a file or folder that a `#[cfg(test)] mod name;`
  declares (`tests.rs`, `tests/mod.rs`, everything in `tests/`);
  - an inline item under `#[cfg(test)]`: a `mod tests { .. }`,
  a helper `fn` or `impl`;
  - the integration tests and benches of a crate
  (`<crate>/tests/`, `<crate>/benches/`).
Everything else is code that runs. Each line is also sorted into code,
comment and blank; a line with any code on it is
code, even when it ends in a comment. `target/` folders are skipped.

    # the workspace this script sits in
    python3 scripts/count_lines.py
    # another one
    python3 scripts/count_lines.py path/to/dir
    # also the biggest files of each kind
    python3 scripts/count_lines.py --files
    # keep the compiler's tests under `compiler`
    python3 scripts/count_lines.py --no-split

The tests of most stages are in `crates/compiler/src/tests/`:
they compile sol and look at a stage's output. Those files are
counted under the crate they test (`STAGE_OF_TEST`).
Files that take a language feature through every stage, typed and run,
are counted under "end to end",
and a file the table does not list stays under `compiler`.
"""

import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
MOD_DECLARATION = re.compile(
    r"(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)

PACKAGE_NAME = re.compile(r'^\s*name\s*=\s*"([^"]+)"', re.MULTILINE)
RAW_STRING = re.compile(r'(?:b|c)?r(#*)"')
# a raw string only where a name does not go on before it: `br"..."` is one,
# the `r"` of `bar"` is not
SPECIAL = re.compile(r'\n|//|/\*|(?<![A-Za-z0-9_])[bc]?r#*"|"|\'')
STRING_REST = re.compile(r'(?:[^"\\]|\\.)*"', re.DOTALL)
NOT_NEWLINE = re.compile(r"[^\n]")


# The folder of the compiler's tests, 
# and for each of its files the crate it tests.
COMPILER_TESTS = Path("crates/compiler/src/tests")
END_TO_END = "end to end"
STAGE_OF_TEST = {
    **dict.fromkeys(["parse"], "parser"),
    **dict.fromkeys(["resolve"], "resolve"),
    **dict.fromkeys(
        ["lower", "lower_items", "lower_nested", "lower_printout", "type_spans"], 
        "lowering",
    ),
    **dict.fromkeys([
        "typeck_bodies", "typeck_calls", "typeck_driver", "typeck_flow",
        "typeck_generics", "typeck_items", "typeck_target", "traits",
        "bounds", "associated", "implicit", "auto_clone", "operators",
        "trait_objects", "reborrow", "casts", "conversions",
        "const_generics", "qualified_types", "templates", "limited_types",
        "const_eval", "constants", "const_statements", "array_lengths",
        "reflection",
    ], "typeck"),
    **dict.fromkeys(["mir_print"], "mir"),
    **dict.fromkeys(["mir_lower"], "builder"),
    **dict.fromkeys(
        ["borrows", "moves", "lifetimes", "outlives", "drops", "unwinding"],
        "borrowck",
    ),
    **dict.fromkeys(["mono"], "mono"),
    **dict.fromkeys(["layout"], "layout"),
    **dict.fromkeys(["interpreter", "heap"], "interpreter"),
    **dict.fromkeys(["llvm", "differential"], "llvm"),
    **dict.fromkeys(["fault_text", "fault_fixes"], "faults"),
    **dict.fromkeys([
        "array_methods", "arrays", "closures", "consumers", "dynamic_arrays",
        "enums", "for_loops", "format_strings", "generators", "indexing",
        "local_types", "member_types", "nested", "output", "pointers",
        "primitives", "printing", "slices", "std_methods", "strings",
        "tuples", "unsafe_blocks", "variant_blocks", "limits",
    ], END_TO_END),
}


def stage_of_test(path, root):
    """The crate a file of the compiler's tests is about,
     or `None` when it is not one of them."""
    relative = path.relative_to(root)
    if COMPILER_TESTS not in relative.parents:
        return None
    first = relative.relative_to(COMPILER_TESTS).parts[0]
    return STAGE_OF_TEST.get(Path(first).stem, "compiler")


def strip(text):
    """The text with comments and the insides of strings
    and chars replaced by spaces (newlines kept),
    and for each line whether a comment was on it.
    Braces and attributes can then be found
    without being fooled by `"{"` or `// }`."""
    out = list(text)
    commented = set()
    line = 0
    i, n = 0, len(text)

    def blank(start, end):
        nonlocal line
        segment = text[start:end]
        line += segment.count("\n")
        out[start:end] = NOT_NEWLINE.sub(" ", segment)

    while i < n:
        # jump to the next place where something starts: a newline, a comment,
        # a string or a char
        found = SPECIAL.search(text, i)
        if not found:
            break
        i = found.start()
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i)
            end = n if end < 0 else end
            commented.add(line)
            blank(i, end)
            i = end
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            first = line
            blank(i, j)
            commented.update(range(first, line + 1))
            i = j
        elif c in "bcr" and (m := RAW_STRING.match(text, i)):
            close = '"' + m.group(1)
            end = text.find(close, m.end())
            end = n if end < 0 else end + len(close)
            blank(m.end(), end - len(close))
            i = end
        elif c == '"':
            end = STRING_REST.match(text, i + 1)
            j = end.end() - 1 if end else n
            blank(i + 1, j)
            i = j + 1
        elif c == "'":
            # a char ('x', '\n', '\u{1F600}') or a lifetime ('a, 'static)
            if i + 1 < n and text[i + 1] == "\\":
                # past the escaped character, which may be a `'`
                end = text.find("'", i + 3)  
            elif i + 2 < n and text[i + 2] == "'":
                end = i + 2
            else:
                end = -1
            if end < 0:
                i += 1
            else:
                blank(i + 1, end)
                i = end + 1
        else:
            i += 1
    return "".join(out), commented


def matching_brace(code, open_at):
    depth = 0
    for k in range(open_at, len(code)):
        if code[k] == "{":
            depth += 1
        elif code[k] == "}":
            depth -= 1
            if depth == 0:
                return k
    return len(code) - 1


def test_items(code):
    """The ranges of characters under `#[cfg(test)]`,
    and the names of the modules it declares in other files."""
    ranges, declared = [], []
    for m in CFG_TEST.finditer(code):
        rest = code[m.end():]
        # the item ends at its first `;` or at the brace that closes its first `{`,
        # whichever comes first
        semicolon, brace = rest.find(";"), rest.find("{")
        if semicolon >= 0 and (brace < 0 or semicolon < brace):
            if declaration := MOD_DECLARATION.match(rest.lstrip()):
                declared.append(declaration.group(1))
            ranges.append((m.start(), m.end() + semicolon))
        elif brace >= 0:
            ranges.append((m.start(), matching_brace(code, m.end() + brace)))
    return ranges, declared


def module_folder(path):
    """Where the files of a file's child modules are: `a/b.rs` has them in `a/b/`,
    `mod.rs`, `lib.rs` and `main.rs` beside it."""
    if path.name in ("mod.rs", "lib.rs", "main.rs"):
        return path.parent
    return path.with_suffix("")


def crate_of(path, root, cache):
    """The package name of the nearest `Cargo.toml` above `path`."""
    for folder in path.parents:
        if folder in cache:
            return cache[folder]
        manifest = folder / "Cargo.toml"
        if manifest.is_file():
            text = manifest.read_text(encoding="utf-8", errors="replace")
            package = text.split("[package]", 1)
            name = PACKAGE_NAME.search(package[1]) if len(package) == 2 else None
            if name:
                cache[folder] = (name.group(1), folder)
                return cache[folder]
        if folder == root:
            break
    return (path.parent.name, path.parent)


def count(root, split=True):
    files = sorted(p for p in root.rglob("*.rs") if "target" not in p.relative_to(root).parts)
    stripped = {}
    test_files, test_folders = set(), set()
    crates = {}

    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        code, commented = strip(text)
        ranges, declared = test_items(code)
        stripped[path] = (text, code, commented, ranges)
        folder = module_folder(path)
        for name in declared:
            test_files.update({folder / f"{name}.rs", folder / name / "mod.rs"})
            test_folders.add(folder / name)
        crate, crate_root = crate_of(path, root, crates)
        for special in ("tests", "benches"):
            test_folders.add(crate_root / special)

    # crate -> "code|test" + "_code|_comment|_blank" -> lines
    totals = defaultdict(lambda: defaultdict(int))
    per_file = []
    for path in files:
        text, code, commented, ranges = stripped[path]
        whole_file = path in test_files or not test_folders.isdisjoint(
            path.parents
        )

        test_lines = set()
        for start, end in ranges:
            test_lines.update(
                range(code.count("\n", 0, start), code.count("\n", 0, end) + 1)
            )

        crate, _ = crate_of(path, root, crates)
        stage = stage_of_test(path, root) if split else None
        file_counts = defaultdict(int)
        # the newline that ends the last line starts no line of its own
        lines = zip(
            text.removesuffix("\n").split("\n"),
            code.removesuffix("\n").split("\n"),
        )

        for number, (original, kept) in enumerate(lines):
            kind = "test" if whole_file or number in test_lines else "code"
            owner = stage if stage and kind == "test" else crate
            if kept.strip():
                what = "code"
            elif number in commented:
                what = "comment"
            elif not original.strip():
                what = "blank"
            else:
                # a line that is all string, the middle of a multi-line literal
                what = "code"  
            totals[owner][f"{kind}_{what}"] += 1
            file_counts[f"{kind}_{what}"] += 1
        per_file.append((path.relative_to(root), file_counts))
    return totals, per_file


def table(rows, headers):
    widths = [
        max(len(str(row[k])) for row in rows + [headers])
        for k in range(len(headers))
    ]

    line = lambda row: "  ".join(str(cell).rjust(w) if k else str(cell).ljust(w) for k, (cell, w) in enumerate(zip(row, widths)))
    print(line(headers))
    print("  ".join("-" * w for w in widths))
    for row in rows[:-1]:
        print(line(row))
    print("  ".join("-" * w for w in widths))
    print(line(rows[-1]))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("root", nargs="?", default=Path(__file__).resolve().parent.parent, type=Path)
    parser.add_argument("--files", action="store_true", help="also list the ten biggest files of code and of tests")
    parser.add_argument("--no-split", action="store_true", help="count the compiler's tests under `compiler`, not their stage")
    args = parser.parse_args()
    root = args.root.resolve()
    if not root.is_dir():
        sys.exit(f"{root} is not a folder")

    totals, per_file = count(root, split=not args.no_split)
    keys = ["code_code", "code_comment", "code_blank", "test_code", "test_comment", "test_blank"]
    rows = []
    for crate in sorted(totals, key=lambda c: -totals[c]["code_code"]):
        t = totals[crate]
        share = f'{t["test_code"] / t["code_code"]:.2f}' if t["code_code"] else "-"
        rows.append([crate] + [t[k] for k in keys] + [share])
    sums = [sum(totals[c][k] for c in totals) for k in keys]
    rows.append(["total"] + sums + [f"{sums[3] / sums[0]:.2f}" if sums[0] else "-"])

    print(f"Rust lines in {root}\n")
    table(rows, ["crate", "code", "comments", "blank", "tests", "comments", "blank", "tests/code"])
    everything = sum(sums)
    print(f"\ncode that runs: {sums[0]:,} lines; unit tests: {sums[3]:,} lines; "
          f"with comments and blank lines: {everything:,} lines in {len(per_file)} files")

    if args.files:
        for kind in ("code", "test"):
            print(f"\nbiggest files of {'tests' if kind == 'test' else 'code'}:")
            biggest = sorted(per_file, key=lambda f: -f[1][f"{kind}_code"])[:10]
            for path, counts in biggest:
                if counts[f"{kind}_code"]:
                    print(f"  {counts[f'{kind}_code']:6,}  {path}")


if __name__ == "__main__":
    main()
