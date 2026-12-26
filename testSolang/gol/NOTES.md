# testSolang/gol: beacon

A small web-analytics service, written the way you would write it in Go or Swift, in **gol** (GOL.md), with
the hot path in **sol**. Sites upload access logs; beacon keeps a summary per upload, a latency histogram per
site, and pushes new reports to live dashboards that log to a file. Not compiled: neither gol nor the async
part of sol exists yet. It checks that the gol design holds up in a real-shaped program.

```
POST /sites/docs/logs            upload an access log, get the summary back as JSON
GET  /sites/docs                 totals and owner
GET  /sites/docs/reports.csv     every report
POST /sites/docs/dashboards      start a dashboard that logs new reports
GET  /metrics                    uploads and lines, counted by the upload workers
```

## Layout

| file | language | what it shows |
|---|---|---|
| `src/main.gol` | gol | `async main`, string literals as `str`, `->Err{..}?` |
| `src/model/model.gol` | gol | `shared struct` (`Account`, `Site`), a `weak` back link, a plain value (`Report`) holding a sol struct, methods taking `this` |
| `src/store/store.gol` | gol | `Sync.(..)` on a fresh value, copying a `Sync` handle into `spawn.parallel`, `Sol.(body)` into sol, `#[from]` on a sol fault, `.Some{..}` as a statement |
| `src/store/test_store.gol` | gol | identity (`same`), shared objects seen through two handles, copy-on-write arrays as values |
| `src/live/feed.gol` | gol | callbacks in a field, a weak capture `Fn{weak dash, report => ..}`, `Drop` (`File`) on a shared type, the `StrongCaptureCycle` it avoids |
| `src/api/routes.gol` | gol | async closures as handlers, a `sol { }` block building CSV in a sol `StringBuilder` over a gol slice |
| `src/fast/parse.sol` | sol | zero-copy parsing into a view type `Line&`, an `as &str` enum, a lifetime introduced by first use (`field<I: Iterator<Item = &'a str>>`, O140) |
| `src/fast/stats.sol` | sol | in-place sorting, a `Map<&str, u64>` keyed by views, `[&mut]u64` filled from gol, `.copy` only for the top paths |
| `src/fast/test_fast.sol` | sol | ordinary sol tests |

`fast` is the only sol package; a package is all `.sol` or all `.gol` (GOL.md 1).

## Where each language is used, and why

- **gol** for everything with identity and shared state: accounts, sites, the store, feeds, dashboards,
  request handling. None of it names a lifetime, and none of it would be faster in sol in a way that matters.
- **sol** for the per-line work of an upload: parsing borrows the text instead of copying a path per line,
  summarising sorts a plain `[dyn]u32` in place and counts with view keys.
- **`sol { }`** for one loop in gol code where the copy-on-write checks of a growing string would add up.

The crossings, all from GOL.md 7: `analyse(&text)` passes a slice, `Sol.(body)` hands the request body to
sol (O(1): the body is unique), sol's `Analysis` comes back as a gol value, and `site.record(.., &analysis.buckets)`
passes a gol array back as a sol slice.

## What writing it turned up

Added to GOL.md (G18):
- String literals are `str` in gol. Writing `.None{ "8080".copy }` in Swift-style code read badly.
- Closure fields are left out of the type-level `DropInCycle` check. `Dashboard` owns a `File` and reaches
  `Feed`, whose field holds closures; counted at the type level, every shared type with a callback field and a
  resource would be an error. The stored closure is checked instead (`StrongCaptureCycle`).
- Copying a `Sync<T>` copies the handle, which is how the upload worker gets the metrics.

Rules that caught mistakes while writing:
- A closure capturing a reference (`a` bound by `is Ok(a)`) inside the upload worker: `RefEscapes`. The value is
  copied out first.
- Assigning a field of a `Summary` copy from another package: fields are assignable only in the declaring
  package (O132), in gol as in sol. The test checks copy-on-write with an array instead.

Open, from this sample:
- Handlers run as plain spawns on one thread, which is what makes `Store` usable from every handler without
  `Sync`. That is `std.http`'s choice here; a server that spreads connections over threads would need
  `Sync.(store)` and lose per-field access. GOL.md does not yet say how a library declares which it does.
- `Sol.(body)` is free only if the server hands over a unique buffer; whether a request body from a sol
  crate arrives in gol without a copy is GOL.md's open layout question.

## Assumed APIs

- `std.http` (stubbed in `crates/compiler/standard`): `Server.bind(addr) Res<Server, IoError>` (async), `post`/`get(path, handler)`,
  `run()` (async), `Request.param(name) ?str`, `Request.body() str`, `Response.text(status, body)`,
  `Response.json(status, body)`, `Response.status(code)`.
- `std.json`: `toString(&value) Res<str, JsonError>` (SERDE.md 5).
- Prelude: `str.stripSuffix(&str) ?&str`, `Iterator.position`, `[dyn]T.sortUnstable()`, `sortBy`,
  `Ordering.then`, `StringBuilder.push(&str)` / `build()`, `SystemTime.now()` with `Display`,
  `File.create`, `writeAll(&str)`, `eprintln`, `Sync.lock(Fn(&mut T) R) R`.
