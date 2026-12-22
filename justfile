# Personal fork of winpax/sfsu - local use only, not for publishing.
# Recipes run in pwsh on Windows; multi-step bodies live in scripts/<recipe-name>.ps1.

set quiet
set shell := ["pwsh", "-NoLogo", "-NoProfile", "-CommandWithArgs"]

# List recipes.
[private]
default:
    just --list

# Clone missing upstream mirrors and init submodules; no arg = dry run, apply = do it
[positional-arguments]
setup *args:
    $a = @($args | Select-Object -Skip 1); & "{{ justfile_directory() }}/scripts/setup.ps1" @a; exit $LASTEXITCODE

# Fetch upstream and report drift + .rs merge overlap; exit 2 when upstream is ahead
upstream-check:
    & "{{ justfile_directory() }}/scripts/upstream-check.ps1"; exit $LASTEXITCODE

# Debug build for iteration -> target/debug/sfsu.exe
build:
    cargo build; if ($LASTEXITCODE) { exit $LASTEXITCODE }
    echo "ok: target/debug/sfsu.exe"

# Debug build installed to ~/.local/bin/sfsu.exe (fast; daily use while iterating)
install:
    cargo build; if ($LASTEXITCODE) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force "$HOME/.local/bin" | Out-Null
    Copy-Item "target/debug/sfsu.exe" "$HOME/.local/bin/sfsu.exe" -Force
    echo 'ok: installed ~/.local/bin/sfsu.exe (debug)'

# Release build installed to ~/.local/bin/sfsu.exe (slow: full LTO relink every time)
install-release:
    cargo build --release; if ($LASTEXITCODE) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force "$HOME/.local/bin" | Out-Null
    Copy-Item "target/release/sfsu.exe" "$HOME/.local/bin/sfsu.exe" -Force
    echo 'ok: installed ~/.local/bin/sfsu.exe (release)'
