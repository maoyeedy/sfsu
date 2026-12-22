# sfsu - personal fork

- Local-only fork of winpax/sfsu: never push, publish, or open PRs from this tree. Upstream maintainers ban AI agents (no-agents.md), which is why this fork exists.
- `upstream/` holds read-only reference mirrors cloned by `just setup apply` from `upstream/repos.txt`; diff against them, never edit or commit inside them.

## Fork structure

- Fork-owned .rs code lives in `crates/cat-highlight` (tokenizer, build-time palettes, highlighting, OSC 11 detection); it reads upstream's `crates/themes/assets` in place, so treat those assets as read-only
- Keep upstream-owned files byte-identical to upstream so its .rs updates merge cleanly; the only hooks are in `src/commands/app/cat.rs` (import, `--theme` flag, one highlight call) and dependency lines in root `Cargo.toml`
- Sync upstream with `just upstream-check` (exit 2 means drift), then `git merge upstream/<branch>`; expect conflicts only in `Cargo.toml`/`Cargo.lock` and at the `cat.rs` hooks

## Tasks

Tasks run through `just` (`just --list`). After a fresh clone, run `just setup apply` (submodules, upstream mirrors) before the first build.

## Pitfalls

- The release profile sets `lto = "fat"` and `codegen-units = 1`, so every release build is a full multi-minute LTO relink; prefer `just build` and `just install` while iterating
- Theme auto-detection asks the terminal directly (OSC 11 via terminal-colorsaurus); the Windows Console API palette does not reflect the Windows Terminal background, so never make it the primary signal
