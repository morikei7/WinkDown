# Builds frontend/ from MarkEdit's CoreEditor (unmodified upstream sources).
#
# - Clones MarkEdit at the pinned commit if $UpstreamDir doesn't exist
# - Builds CoreEditor with Vite (lint and the Swift codegen are skipped)
# - Copies dist into frontend/ with the /chunk-loader/ layout the HTML expects
# - Injects default-config.json into the "{{EDITOR_CONFIG}}" placeholder
# - Strips Apple's SF Mono fonts (NOT redistributable outside Apple platforms);
#   the editor falls back to ui-monospace / Cascadia Mono / Consolas
# - Copies the preview/ popover pages
#
# Requirements: git, Node 22+, corepack.

param(
  [string]$UpstreamDir = "",
  [string]$UpstreamCommit = "2d3cfdfa18ab77a0e761432ae014bdb6ef222cc6"
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
if ($UpstreamDir -eq "") { $UpstreamDir = Join-Path $repo "..\markedit-src" }

if (-not (Test-Path $UpstreamDir)) {
  git clone https://github.com/MarkEdit-app/MarkEdit.git $UpstreamDir
  git -C $UpstreamDir checkout $UpstreamCommit
}

Push-Location (Join-Path $UpstreamDir "CoreEditor")
try {
  corepack yarn install
  corepack yarn vite build
} finally {
  Pop-Location
}

$src = Join-Path $UpstreamDir "CoreEditor\dist"
$dst = Join-Path $repo "frontend"

Remove-Item (Join-Path $dst "index.html"), (Join-Path $dst "chunk-loader") -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $dst "chunk-loader") | Out-Null
Copy-Item (Join-Path $src "chunks") (Join-Path $dst "chunk-loader\chunks") -Recurse

# Apple SF Mono may not be redistributed
Remove-Item (Join-Path $dst "chunk-loader\chunks\SF-Mono-*.woff2") -ErrorAction SilentlyContinue

$html = Get-Content (Join-Path $src "index.html") -Raw
$html = $html -replace '(?s)@font-face\s*\{.*?\}\s*', ''
$cfg = Get-Content (Join-Path $repo "default-config.json") -Raw
$patched = $html.Replace('"{{EDITOR_CONFIG}}"', $cfg)
if ($patched -eq $html) { throw 'EDITOR_CONFIG placeholder not found in index.html' }
if ($patched -match 'SF-Mono') { throw 'SF Mono references remain in index.html' }
[IO.File]::WriteAllText((Join-Path $dst "index.html"), $patched)

$cssLeftovers = Get-ChildItem (Join-Path $dst "chunk-loader\chunks") -Filter *.css |
  Where-Object { (Get-Content $_.FullName -Raw) -match 'SF-Mono' }
if ($cssLeftovers) { throw "SF Mono references remain in: $($cssLeftovers.Name -join ', ')" }

Copy-Item (Join-Path $repo "preview") (Join-Path $dst "preview") -Recurse -Force

Write-Output "frontend/ built from MarkEdit CoreEditor @ $UpstreamCommit (SF Mono stripped)"
