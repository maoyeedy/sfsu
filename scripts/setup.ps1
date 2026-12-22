param([Parameter(Position = 0, ValueFromRemainingArguments = $true)][string[]]$Mode)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $root 'upstream/repos.txt'

$words = @($Mode | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
$apply = $false
switch ($words.Count) {
    0 { }
    1 {
        if ($words[0] -ne 'apply') {
            [Console]::Error.WriteLine("unknown argument '$($words[0])'; valid values: apply (no argument = dry run)")
            exit 2
        }
        $apply = $true
    }
    default {
        [Console]::Error.WriteLine('too many arguments; valid values: apply (no argument = dry run)')
        exit 2
    }
}

if (-not (Test-Path $manifest)) {
    [Console]::Error.WriteLine("manifest not found: $manifest")
    [Console]::Error.WriteLine('next: create upstream/repos.txt with one "<dir> <origin>" line per mirror')
    exit 1
}

$entries = @()
foreach ($line in Get-Content $manifest) {
    $trimmed = $line.Trim()
    if (-not $trimmed -or $trimmed.StartsWith('#')) { continue }
    $fields = $trimmed -split '\s+'
    if ($fields.Count -lt 2) {
        [Console]::Error.WriteLine("bad manifest line (want: <dir> <origin>): $trimmed")
        exit 2
    }
    $entries += [pscustomobject]@{ Dir = $fields[0]; Origin = $fields[1] }
}

$status = & git -C $root submodule status
if ($LASTEXITCODE -ne 0) {
    [Console]::Error.WriteLine('git submodule status failed')
    exit 1
}
$submodulesDirty = @($status | Where-Object { $_ -match '^-' }).Count -gt 0

$missing = @($entries | Where-Object { -not (Test-Path (Join-Path $root "upstream/$($_.Dir)")) })

if (-not $apply) {
    foreach ($e in $missing) { Write-Output "create upstream/$($e.Dir)" }
    if ($submodulesDirty) { Write-Output 'update submodules' }
    $n = $missing.Count
    if ($submodulesDirty) { $n++ }
    if ($n -eq 0) {
        Write-Output 'ok: nothing to do'
    } else {
        $word = if ($n -eq 1) { 'change' } else { 'changes' }
        Write-Output "dry run: $n $word; rerun with: apply"
    }
    exit 0
}

$cloned = 0
$failed = $false
foreach ($e in $missing) {
    $target = Join-Path $root "upstream/$($e.Dir)"
    Write-Output "create upstream/$($e.Dir)"
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    & git clone $e.Origin $target
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine("clone failed: $($e.Origin)")
        $failed = $true
    } else {
        $cloned++
    }
}
if ($submodulesDirty) {
    Write-Output 'update submodules'
    & git -C $root submodule update --init --recursive
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine('submodule update failed')
        $failed = $true
    }
}
if ($failed) {
    [Console]::Error.WriteLine('next: fix the error above and rerun with: apply')
    exit 1
}
$present = $entries.Count - $missing.Count
$subNote = if ($submodulesDirty) { 'submodules updated' } else { 'submodules ok' }
Write-Output "ok: $cloned cloned, $present already present, $subNote"
exit 0
