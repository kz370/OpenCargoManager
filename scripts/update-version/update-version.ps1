<#
.SYNOPSIS
    Updates the OpenCargoManager version across manifests, Cargo.lock, changelog,
    release notes, and website/README links.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Version,

    [switch]$DryRun,
    [switch]$Unreleased,
    [switch]$Force,
    [switch]$Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Help) {
    Write-Host @"
OpenCargoManager Version Update Script

Usage:
  scripts\update-version.bat <x.y.z> [-DryRun] [-Unreleased] [-Force]
  scripts\update-version.bat          (interactive mode)

Options:
  -DryRun      Show planned edits without writing any files.
  -Unreleased  Mark CHANGELOG heading as [x.y.z] - Unreleased.
  -Force       Overwrite release date in existing [x.y.z] heading if present.
  -Help        Show this help message.
"@
    exit 0
}

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot '..\..')

function Read-CurrentVersion {
    $cargoToml = Get-Content (Join-Path $RepoRoot 'Cargo.toml') -Raw
    if ($cargoToml -match '(?ms)\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
        return $Matches[1]
    }
    throw 'Could not locate [workspace.package] version in Cargo.toml.'
}

$Current = Read-CurrentVersion

if (-not $Version) {
    Write-Host "Current version: $Current" -ForegroundColor Cyan
    $Version = (Read-Host 'Enter new version (x.y.z)').Trim()
}

if ($Version.StartsWith('v')) { $Version = $Version.Substring(1) }
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Invalid semver version '$Version'. Expected format: X.Y.Z (e.g. 0.2.0)."
}

$Today = (Get-Date).ToString('yyyy-MM-dd')
$Changes = [System.Collections.Generic.List[object]]::new()

function Queue-Edit {
    param(
        [string]$RelPath,
        [scriptblock]$Transform,
        [bool]$CreateIfMissing = $false,
        [string]$DefaultContent = ''
    )
    $full = Join-Path $RepoRoot $RelPath
    if (-not (Test-Path $full)) {
        if ($CreateIfMissing) {
            $Changes.Add([pscustomobject]@{
                Path = $RelPath
                Full = $full
                Content = $DefaultContent
                Action = 'CREATE'
            })
        }
        return
    }
    $orig = [System.IO.File]::ReadAllText($full, [System.Text.UTF8Encoding]::new($false))
    $next = & $Transform $orig
    if ($next -ne $orig) {
        $Changes.Add([pscustomobject]@{
            Path = $RelPath
            Full = $full
            Content = $next
            Action = 'UPDATE'
        })
    }
}

# 1. Root Cargo.toml ([workspace.package] version)
Queue-Edit 'Cargo.toml' {
    param($text)
    $updated = [regex]::Replace(
        $text,
        '(?ms)(\[workspace\.package\].*?^version\s*=\s*")[^"]+(")',
        ('${1}' + $Version + '${2}'),
        1
    )
    if ($updated -eq $text -and $Current -ne $Version) {
        throw 'Failed to update [workspace.package] version in Cargo.toml.'
    }
    return $updated
}

# 2. app/src-tauri/tauri.conf.json
Queue-Edit 'app/src-tauri/tauri.conf.json' {
    param($text)
    $updated = [regex]::Replace(
        $text,
        '("version"\s*:\s*")[^"]+(")',
        ('${1}' + $Version + '${2}'),
        1
    )
    if ($updated -eq $text -and $Current -ne $Version) {
        throw 'Failed to update version in app/src-tauri/tauri.conf.json.'
    }
    return $updated
}

# 3. app/package.json
Queue-Edit 'app/package.json' {
    param($text)
    $updated = [regex]::Replace(
        $text,
        '("version"\s*:\s*")[^"]+(")',
        ('${1}' + $Version + '${2}'),
        1
    )
    if ($updated -eq $text -and $Current -ne $Version) {
        throw 'Failed to update version in app/package.json.'
    }
    return $updated
}

# 4. Cargo.lock (workspace crates only)
Queue-Edit 'Cargo.lock' {
    param($text)
    $updated = $text
    foreach ($pkg in @('ocm-core', 'ocm-cli', 'open-cargo-manager')) {
        $pattern = '(?ms)(name\s*=\s*"' + [regex]::Escape($pkg) + '"\r?\nversion\s*=\s*")[^"]+(")'
        $updated = [regex]::Replace($updated, $pattern, ('${1}' + $Version + '${2}'), 1)
    }
    return $updated
}

# 5. CHANGELOG.md
$headingDate = if ($Unreleased) { 'Unreleased' } else { $Today }
Queue-Edit 'CHANGELOG.md' {
    param($text)
    $existingPattern = '(?m)^## \[' + [regex]::Escape($Version) + '\].*$'
    if ($text -match $existingPattern) {
        if ($Force) {
            return [regex]::Replace($text, $existingPattern, "## [$Version] — $headingDate", 1)
        }
        return $text
    }
    $entry = "## [$Version] — $headingDate`n`n### Changed`n- Summarize user-facing changes here.`n`n"
    if ($text -match '(?m)^## \[') {
        return [regex]::Replace($text, '(?m)^(?=## \[)', $entry, 1)
    }
    return $text.TrimEnd() + "`n`n" + $entry
}

# 6. release-notes/v<version>.md (draft template if missing)
$rnRel = "release-notes/v$Version.md"
$rnTemplate = @"
# OpenCargoManager v$Version

## Highlights
- Summarize the main user-facing improvements in one short sentence each.

## Downloads (Windows x64)
- **Installer (``OpenCargoManager-$Version-setup.exe``)** — Runs as Administrator so you can install cleanly to ``C:\Program Files\OpenCargoManager``.
- **Portable (``OpenCargoManager-$Version-portable-win-x64.zip``)** — Unzip and run ``ocm.exe`` or ``ocmc.exe`` anywhere without installing.
- **Checksums (``SHA256SUMS.txt``)** — Verify download integrity with SHA-256.
"@
Queue-Edit $rnRel { param($text) return $text } -CreateIfMissing $true -DefaultContent ($rnTemplate + "`n")

# 7. README.md (optional version badge / installer names)
Queue-Edit 'README.md' {
    param($text)
    $u = [regex]::Replace($text, 'version-\d+\.\d+\.\d+-', "version-$Version-")
    $u = [regex]::Replace($u, 'OpenCargoManager-\d+\.\d+\.\d+-setup\.exe', "OpenCargoManager-$Version-setup.exe")
    $u = [regex]::Replace($u, 'OpenCargoManager-\d+\.\d+\.\d+-portable-win-x64\.zip', "OpenCargoManager-$Version-portable-win-x64.zip")
    return $u
}

# 8. index.html (optional installer/portable links or version strings)
Queue-Edit 'index.html' {
    param($text)
    $u = [regex]::Replace($text, 'OpenCargoManager-\d+\.\d+\.\d+-setup\.exe', "OpenCargoManager-$Version-setup.exe")
    $u = [regex]::Replace($u, 'OpenCargoManager-\d+\.\d+\.\d+-portable-win-x64\.zip', "OpenCargoManager-$Version-portable-win-x64.zip")
    $u = [regex]::Replace($u, 'v\d+\.\d+\.\d+', "v$Version")
    return $u
}

if ($Changes.Count -eq 0) {
    Write-Host "Everything is already at version $Version." -ForegroundColor Green
    exit 0
}

Write-Host "`nPlanned changes ($Current -> $Version):" -ForegroundColor Cyan
foreach ($c in $Changes) {
    Write-Host ("  [{0}] {1}" -f $c.Action, $c.Path) -ForegroundColor Yellow
}

if ($DryRun) {
    Write-Host "`nDry run complete — no files written." -ForegroundColor DarkGray
    exit 0
}

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
foreach ($c in $Changes) {
    $dir = Split-Path -Parent $c.Full
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    [System.IO.File]::WriteAllText($c.Full, $c.Content, $utf8NoBom)
}

Write-Host "`nUpdated $($Changes.Count) file(s) to version $Version." -ForegroundColor Green
Write-Host "Next steps:" -ForegroundColor Cyan
Write-Host "  1. Fill in release-notes/v$Version.md and CHANGELOG.md"
Write-Host "  2. Run scripts\build-installer.bat"
Write-Host "  3. Commit, tag v$Version, and push to trigger the Windows release build"
