param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$versionNormalized = $Version.Trim().TrimStart([char[]]@('v', 'V'))
if ($versionNormalized -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
    throw "Invalid SemVer version '$Version'. Expected X.Y.Z (optionally with pre-release suffix)."
}
$tag = "v$versionNormalized"
$root = Split-Path -Parent $PSScriptRoot
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Read-Utf8([string]$Path) {
    return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
}

function Write-Utf8([string]$Path, [string]$Content) {
    [System.IO.File]::WriteAllText($Path, $Content, $utf8NoBom)
}

function Update-WithRegex([string]$RelativePath, [string]$Pattern, [string]$Replacement, [string]$Description) {
    $path = Join-Path $root $RelativePath
    if (-not (Test-Path $path)) {
        Write-Warning "Skip ${Description}: $RelativePath not found"
        return
    }
    $content = Read-Utf8 $path
    $newContent = [regex]::Replace($content, $Pattern, $Replacement, [System.Text.RegularExpressions.RegexOptions]::Multiline)
    if ($newContent -eq $content) {
        Write-Warning "No changes in $RelativePath ($Description)"
        return
    }
    Write-Utf8 $path $newContent
    Write-Host "Updated $RelativePath ($Description)"
}

# backend/Cargo.toml: first `version = "..."` (package section)
Update-WithRegex 'backend/Cargo.toml' '(?m)^(version\s*=\s*")[^"]+(")' ('${1}' + $versionNormalized + '${2}') 'Cargo.toml version'

# frontend/package.json
Update-WithRegex 'frontend/package.json' '("version"\s*:\s*")[^"]+(")' ('${1}' + $versionNormalized + '${2}') 'package.json version'

# .env.example and deploy/.env.example
Update-WithRegex '.env.example' '(?m)^VERSION=.*$' "VERSION=$tag" '.env.example VERSION'
Update-WithRegex 'deploy/.env.example' '(?m)^VERSION=.*$' "VERSION=$tag" 'deploy/.env.example VERSION'

# deploy/docker-compose.yml image tag default
Update-WithRegex 'deploy/docker-compose.yml' '(ghcr\.io/asmadeusx/tapiora-backend:)\$\{VERSION:-[^}]+\}' ('${1}' + '${VERSION:-' + $tag + '}') 'docker-compose image default'

# docs/index.html (lines containing data-version)
$docsIndex = Join-Path $root 'docs/index.html'
if (Test-Path $docsIndex) {
    $content = Read-Utf8 $docsIndex
    $lines = $content -split "`n"
    $changed = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match 'data-version') {
            $updated = [regex]::Replace($lines[$i], 'v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?', $tag)
            if ($updated -ne $lines[$i]) {
                $lines[$i] = $updated
                $changed = $true
            }
        }
    }
    if ($changed) {
        Write-Utf8 $docsIndex ($lines -join "`n")
        Write-Host 'Updated docs/index.html (landing version)'
    } else {
        Write-Warning 'No changes in docs/index.html'
    }
} else {
    Write-Warning 'Skip landing version: docs/index.html not found'
}

# README.md and README_EN.md (all vX.Y.Z tags)
Update-WithRegex 'README.md' 'v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?' $tag 'README.md version'
Update-WithRegex 'README_EN.md' 'v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?' $tag 'README_EN.md version'

# CHANGELOG.md: insert section after [Unreleased] if absent
$changelog = Join-Path $root 'CHANGELOG.md'
if (Test-Path $changelog) {
    $content = Read-Utf8 $changelog
    if ($content -notmatch [regex]::Escape("## [$tag]")) {
        $date = (Get-Date).ToString('yyyy-MM-dd')
        $section = "## [$tag] - $date`n`n### Added`n`n- TBD`n`n"
        $unreleasedPattern = '(?s)(## \[Unreleased\][^\n]*\n(?:.*?))(?=\n## \[|\z)'
        if ($content -match $unreleasedPattern) {
            $content = [regex]::Replace($content, $unreleasedPattern, { param($m) $m.Value.TrimEnd() + "`n`n" + $section }, 1)
        } else {
            $content = $content.TrimEnd() + "`n`n" + $section
        }
        Write-Utf8 $changelog $content
        Write-Host "Updated CHANGELOG.md (added $tag section)"
    } else {
        Write-Warning "CHANGELOG.md already contains $tag"
    }
} else {
    Write-Warning 'Skip CHANGELOG.md: file not found'
}

Write-Host "Version bumped to $tag. No git commit/tag/push was performed."
