# sfsu - personal fork

- Local-only fork of winpax/sfsu: never push, publish, or open PRs from this tree. Upstream maintainers ban AI agents (no-agents.md), which is why this fork exists.
- `upstream/` holds read-only reference mirrors cloned by `just setup apply` from `upstream/repos.txt`; diff against them, never edit or commit inside them.

## Tasks

Tasks run through `just` (`just --list`). After a fresh clone, run `just setup apply` (submodules, upstream mirrors) before the first build.

## Pitfalls

- The release profile sets `lto = "fat"` and `codegen-units = 1`, so every release build is a full multi-minute LTO relink; prefer `just build` and `just install` while iterating
- Theme auto-detection asks the terminal directly (OSC 11 via terminal-colorsaurus); the Windows Console API palette does not reflect the Windows Terminal background, so never make it the primary signal
