# Fetch the upstream remote and report drift vs this fork: per-branch
# ahead/behind counts, and upstream-changed .rs files that overlap the
# fork's own .rs changes (merge-conflict risk). Read-only apart from
# remote-tracking refs. Exit 0 = no drift, 2 = drift, 1 = error.
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

& git -C $root fetch upstream 2>$null | Out-Null
if ($LASTEXITCODE -ne 0) {
    [Console]::Error.WriteLine('warn: git fetch upstream failed; reporting from local refs')
}

$baseOut = & git -C $root merge-base HEAD upstream/trunk 2>$null
if ($LASTEXITCODE -ne 0 -or -not $baseOut) {
    [Console]::Error.WriteLine('no merge-base with upstream/trunk')
    [Console]::Error.WriteLine('next: run: just setup apply, then rerun')
    exit 1
}
$base = "$baseOut".Trim()

# .rs files this fork changed since the merge-base: the conflict surface
$forkRs = @(& git -C $root diff --numstat "$base..HEAD" -- '*.rs' | ForEach-Object { ($_ -split "`t")[2] })

$drift = $false
$branches = @(& git -C $root for-each-ref --format='%(refname:short)' refs/remotes/upstream |
    Where-Object { $_ -notmatch 'HEAD|renovate' -and $_ -ne 'upstream' })
foreach ($b in $branches) {
    $ahead = [int](& git -C $root rev-list --count "HEAD..$b" 2>$null)
    $behind = [int](& git -C $root rev-list --count "$b..HEAD" 2>$null)
    $line = '{0}: ahead {1}, behind {2}' -f $b, $ahead, $behind
    if ($ahead -gt 0) {
        $drift = $true
        $upRs = @(& git -C $root diff --numstat "$base..$b" -- '*.rs' | ForEach-Object { ($_ -split "`t")[2] })
        $overlap = @($upRs | Where-Object { $forkRs -contains $_ })
        if ($overlap.Count -gt 0) {
            $line += "; .rs overlap: $($overlap -join ', ')"
        } else {
            $line += '; .rs overlap: none'
        }
    }
    Write-Output $line
}

if ($drift) {
    Write-Output 'drift: upstream has commits this fork lacks'
    Write-Output 'next: git merge upstream/<branch>; expect Cargo.toml/Cargo.lock conflicts only'
    exit 2
}
Write-Output 'ok: no upstream drift'
exit 0
