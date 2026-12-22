# sfsu cat performance session report

Date: 2026-12-22. Branch: `fix/cat-theme-detection`.
Commits: `d5d0e669` (perf change), this report.
Request: make `sfsu cat sfsu` ~100x faster; check upstream `scoop cat` for reference.
Outcome: highlighting work ~100x faster; end-to-end in real Windows Terminal
~100ms -> ~32ms (3x); user confirms the command now feels instant.

## Summary

`sfsu cat` deserialized the embedded theme set and re-parsed syntax
definitions on every invocation, then highlighted line-by-line with
fancy-regex and printed per line. For a 1.7KB manifest that cost ~72ms of
color-branch work in debug builds. The fix moves all syntect work to build
time: `crates/themes/build.rs` derives a static per-token-class color palette
per theme by running the same syntect pipeline over a sample document and
aligning the spans with a dependency-free JSON tokenizer. At runtime,
highlighting is one tokenizer pass plus static lookups (~60us debug, ~12us
release). Output is per-character identical to the old path.

The "~1s" the command sometimes felt was environmental, not sfsu: measured in
real Windows Terminal the command never exceeded ~100ms (old) / ~32ms (new).
Likely causes, in order: the starship prompt's `git_status` stalling on a
stale index (documented in `pwsh/docs/starship-perf.md`, up to the 1500ms
`command_timeout`, after every command), and Defender scanning the fresh 48MB
debug binary on the first run after each build/install.

## Probe findings (where the time went, before)

| Component | Cost (debug build) |
| --- | --- |
| Color branch: `load_themes` + runtime syntax parse + fancy-regex highlight + per-line `print!` | ~72ms |
| Process startup + tokio multi_thread + clap (`--version`) | 13.3ms |
| Logger init + config validate + bucket stats + file read (piped `cat` minus `--version`) | ~7ms |
| OSC 11 theme query, responsive terminal | ~0-17ms |
| OSC 11 query, terminal answering neither OSC nor DA1 | ~1000ms (terminal-colorsaurus default timeout) |
| Process creation floor (empty `main`) | 4.5ms |

Method: direct `CreateProcess` timing harness for piped runs; a pywinpty fake
terminal that answers OSC 10/11 + DA1 queries for the color path; probe tabs in
real Windows Terminal 1.25.3521.0 (`Start-Process cmd -NoNewWindow -Wait`,
which attaches the child to the real console) for ground truth. Machine:
Windows 11, 32 cores.

## Upstream `scoop cat` (reference)

`libexec/scoop-cat.ps1` in ScoopInstaller/scoop: `Get-Manifest` finds and
parses the manifest, `ConvertToPrettyJson` re-serializes it (normalizing
formatting), and if the `cat_style` config is set it pipes through `bat`.
No built-in highlighting. sfsu keeps the raw file bytes plus built-in
highlighting, which is faster and needs no `bat` install; behavior kept.

## Change (`d5d0e669`)

- `crates/themes/src/tokenizer.rs` (new): dependency-free JSON/JSONC tokenizer,
  23 token classes mirroring the scope structure of
  `assets/syntax/JSON.sublime-syntax` (keys vs string values, escapes, number
  sign/dot/exponent, keyword word-boundaries, line/block comments with leading
  stars). Shared with the build script via `#[path]`.
- `crates/themes/build.rs` (rewritten): loads the `.tmTheme` files and the
  JSON syntax, highlights a sample document exercising every class with the
  same syntect pipeline the old runtime used, aligns spans with tokenizer
  classes, and emits `palettes.rs`. The build fails loudly on any class/color
  conflict (it caught two real tokenizer bugs during development) or on
  unexercised classes.
- `crates/themes/src/lib.rs` (rewritten): `Palette` struct, generated
  `PALETTES` table, `highlight_json()` (single pass, adjacent same-color tokens
  coalesced), `theme_names()`. No runtime dependencies.
- `src/commands/app/cat.rs`: uses `themes::highlight_json`, single buffered
  write instead of per-line `print!`.
- `Cargo.toml`: syntect removed from the main crate; in `crates/themes` it is
  now a build dependency only. Binary 49.6MB -> 48.1MB (debug); emitted
  ANSI output 7448 -> 5985 chars (~20% smaller, from coalescing).

Known fidelity gaps vs syntect, all on malformed input only (valid JSON/JSONC
is identical): doc block comments (`/**`), empty block comments, merge-conflict
markers, and some `invalid.illegal.*` scopes fall back to plainer classes.

## Verification

- Corpus diff: all 5736 `*.json` files under `~/scoop/buckets` x 4 themes =
  22,944 comparisons of per-character colors, old syntect path vs new
  highlighter: 0 mismatches, 0 text mismatches.
- Real binaries under a simulated terminal (pywinpty answering OSC/DA1), dark
  and light backgrounds: old vs new output identical; theme switching verified
  (dark bg -> Mocha colors, light bg -> Latte colors) in both binaries.
- Real Windows Terminal probes: old vs new output identical in dark and light
  detection scenarios.
- 11 new unit tests in `crates/themes` (table-driven tokenizer tests;
  highlight tests with spec-literal Catppuccin colors taken from the
  `.tmTheme` files; round-trip strip-escapes test; unknown-theme error lists
  available themes). Break-the-line checks: breaking key detection fails the
  build (palette conflict detection); breaking the palette mapping fails
  `mocha_colors_match_catppuccin_spec`.
- Error-path parity: unknown theme still prints
  `Theme '...' not found. Available: [...]` and exits 1.
- Full workspace tests pass, except one pre-existing failure:
  `quork-proc` `sized_string` doc-test, which also fails on the clean tree.

## Benchmarks (after vs before)

In-process color branch, 1.7KB manifest (`extras/bucket/sfsu.json`):

| Path | Debug | Release |
| --- | --- | --- |
| Old syntect highlight (warm) | 5.9ms | 865us |
| Old syntect first call (cold regex compile) + `load_themes` | ~28ms + 6ms | - |
| New `highlight_json` | 60us | 12us |
| Speedup | ~98x | ~71x |

End-to-end `sfsu cat sfsu`:

| Scenario | Old | New |
| --- | --- | --- |
| Piped (no color), direct CreateProcess | 20.5ms | ~20ms (unchanged path) |
| Real Windows Terminal, auto-theme | ~100ms | ~32ms |
| Real Windows Terminal, explicit `--theme` | ~27ms | ~26ms |
| Real Windows Terminal, direct PowerShell invocation | - | ~13ms (PS pipes stdout, color path skipped) |
| Simulated terminal, responsive (pywinpty, includes ~190ms winpty overhead) | 281ms | 217ms |
| Simulated terminal, unresponsive (pays 1s OSC timeout) | 1298ms | 1219ms |
| `--version` (startup floor) | 13.3ms | ~13ms |

The unresponsive-terminal row still pays the terminal-colorsaurus 1s default
timeout by design; real Windows Terminal 1.22+ answers the query in ~6ms, so
it does not apply there. Levers if a non-answering terminal ever matters:
cap `QueryOptions.timeout`, cache the detected mode, or overlap the query
with file I/O on a thread (the last carries a console raw-mode leak risk on
early-exit paths and was deliberately not done).

User acceptance: after installing the new binary, `sfsu cat sfsu` in Windows
Terminal feels instant.

## Loose ends

- Unexplained: in real WT the old binary's auto-theme path measured ~73ms
  slower than its explicit-`--theme` path, while the new binary's delta is
  ~6ms, despite identical query code. A dedicated query-timing probe in WT did
  not produce data. Does not affect the delivered result.
- Pre-existing: debug builds create `./logs/sfsu-*.log` in the current working
  directory on every run, while `cleanup_logs` reads a different directory in
  debug builds (`%LocalAppData%/sfsu/logs`), so cwd log files accumulate
  (14 files in the repo at session time).
- Identified but not applied (need sign-off, app-wide or shared code):
  tokio `current_thread` instead of `multi_thread` (~2ms), lazy log-file
  creation (~1ms, also stops the cwd litter above), early-exit first-match
  bucket search in `cat` (~1-3ms).
- Test harnesses lived in the session temp directory
  (`$TEMP/tmp.geuC9OQlXP`): `runtime.exe` CreateProcess timer, `fake_term.py` /
  `compare.py` / `verify_detection.py` (pywinpty fake terminal),
  `diffcheck.rs` (corpus diff), `probe*.ps1` (real WT probes). Temp is
  ephemeral; the methods above are sufficient to rebuild them.

## Fork diff vs origin (.rs only)

Measured at `e161bec8` (before the debloat pass) against `origin/trunk`
(`fd505a1e`, which is also the merge-base). `origin/fix/cat-theme-detection`
was deleted on the remote, so the local branch has no upstream tracking ref.

| File | + | - |
| --- | --- | --- |
| `crates/themes/src/tokenizer.rs` | 607 | 0 |
| `crates/themes/src/lib.rs` | 268 | 10 |
| `crates/themes/build.rs` | 160 | 28 |
| `src/output/theme.rs` | 84 | 0 |
| `src/commands/app/cat.rs` | 17 | 16 |
| `src/output.rs` | 1 | 0 |
| Total | 1137 | 54 |

6 files changed, 1137 insertions(+), 54 deletions(-), net +1083. The full-tree
diff against the same base is 26 files, +1473/-663; the non-.rs remainder is
fork plumbing (justfile, scripts/setup.ps1, upstream/repos.txt, docs) and the
upstream forge-file deletions (.github, AGENTS.md, CONTRIBUTING.md,
CODE_OF_CONDUCT.md).

## Debloat pass (slopless-pr)

Request: aggressive debloat pass per `~/.claude/skills/slopless-pr`, no PR
(local-only fork; upstream bans AI agents), reshaped so upstream .rs updates
still merge cleanly. Commits: `fa18b45d` (restructure), `9e55ce5f` (trims),
`0a72e55e` (tooling), plus docs.

### What changed

- All fork .rs logic moved into the new fork-owned crate
  `crates/cat-highlight` (tokenizer, build.rs palette derivation,
  `highlight_json`, OSC 11 detection as `detect`); it reads upstream's
  `crates/themes/assets` in place and watches them plus `src/tokenizer.rs`
  via `cargo:rerun-if-changed`.
- `crates/themes/{Cargo.toml,build.rs,src/lib.rs}` and `src/output.rs`
  restored byte-identical to upstream `fd505a1e`.
- Debloat trims: dropped the unreferenced `gix-object` dependency and the
  unused `beta` feature flag (both still present on upstream/next, so expect
  a trivial Cargo.toml conflict when merging it).
- New read-only `just upstream-check` recipe: fetches upstream, reports
  per-branch ahead/behind and upstream-changed .rs files overlapping the
  fork's .rs changes; exit 2 on drift.

### Merge surface, before vs after (vs upstream fd505a1e, .rs only)

| Metric | Before (e161bec8) | After (this pass) |
| --- | --- | --- |
| Upstream-owned .rs files modified | 4 (+446/-54) | 1 (`cat.rs`, +17/-15) |
| Fork-added .rs files (never conflict) | 2 | 4 (`crates/cat-highlight/*`) |
| Total .rs diff | 6 files, +1137/-54 | 5 files, +1169/-15 |

### Verification

- Generated `palettes.rs` byte-identical before/after the move; all 11
  crate unit tests pass in the new location.
- Pre/post binaries produce identical per-character colors under a pywinpty
  fake terminal: 6 packages x dark/light auto-detection, 4 explicit themes,
  and vs the old syntect binary; timing unchanged (218.1ms vs 217.7ms min,
  winpty overhead dominates).
- Workspace tests: only the pre-existing `quork-proc` `sized_string`
  doc-test fails (also fails on the clean tree).
- Trial merges (`git merge-tree`, working tree untouched): vs
  `upstream/next` conflicts only in `Cargo.toml`/`Cargo.lock` (zero .rs);
  vs `upstream/trunk` fully clean. Simulated upstream edits to
  `crates/themes/src/lib.rs` and `src/output.rs`: conflict before the
  restructure, clean merge after; `cat.rs` keeps its hook conflict by
  design.

### Follow-up debloat (second pass, approved)

- Commit `92078453`: deleted `comparison/`, `mise.toml`, `mise.unix.toml`,
  `mise.windows.toml`, `deny.toml`, `CHANGELOG.md`; README build
  instructions now point at `just` (same pattern as `716981f7`). None were
  referenced by code, build scripts or recipes; `cargo build` and the
  imagemagick fixture test still pass.
- `tests/fixtures/` was KEPT after all: `src/hash/formats/rdf.rs:73`
  `include_str!`s the imagemagick RDF in a `#[cfg(test)]` test that passes
  on this base. Upstream's topic branches delete it together with that test.
- Merge cost (measured with `git merge-tree`): modify/delete conflict on
  `CHANGELOG.md` when merging `upstream/next`, plus `deny.toml`/`mise*` for
  `uninstall`, `unified-searching`, `backup-command`; `trunk` unaffected;
  zero .rs conflicts everywhere.
### Third debloat pass (approved)

- Commit `74af3674`: deleted `benches/` entirely (3 criterion benches,
  `commands.ps1`, `.gitignore`) with the three `[[bench]]` blocks and the
  `criterion` dev-dep; pruned the redundant `anyhow`/`rayon`/`tokio`
  dev-dep lines (`url` kept for `--no-default-features` test runs,
  `rstest` kept - used by src tests); added `exclude = ["crates/themes"]`
  to root `[workspace]` so the pristine unused themes crate no longer
  compiles under `--workspace` (files stay byte-identical and mergeable;
  `cat-highlight` still reads `../themes/assets` from disk); cleared
  `logs/` (106 untracked gitignored logs). `sfsu-icon-concepts.pdf`
  deleted per instruction (untracked, no commit).
- Accepted merge cost: modify/delete conflicts on bench files when
  merging `uninstall`/`unified-searching`/`backup-command` (upstream
  itself deletes/churns these benches there); `Cargo.toml` already
  conflicts wholesale on those merges.
- Verified: `cargo build` passes; `cargo test --workspace` passes with
  only the pre-existing `quork-proc` `sized_string` doc-test failure;
  `cargo pkgid -p themes` no longer resolves; lock drops criterion and
  themes (193 lines).
- Still open: the pre-existing cat-session loose ends (tokio
  `current_thread`, lazy log-file creation, early-exit bucket search in
  `cat`; the `./logs` litter source remains - `cleanup_logs` reads a
  different dir in debug builds - though the directory was cleared).
