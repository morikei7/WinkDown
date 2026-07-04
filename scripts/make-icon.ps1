# Regenerates icons/icon.ico (requires ImageMagick 7 and Segoe UI Bold).
# Design: blue->purple gradient rounded square, white "W", small ";)" wink.
$ErrorActionPreference = 'Stop'
$icons = Join-Path (Split-Path $PSScriptRoot -Parent) "icons"

magick -size 512x512 gradient:'#4F8EF7'-'#7C3AED' `
  '(' -size 512x512 xc:black -fill white -draw 'roundrectangle 0,0,511,511,112,112' ')' `
  -alpha off -compose CopyOpacity -composite `
  -font 'C:/Windows/Fonts/segoeuib.ttf' `
  -pointsize 300 -fill white -gravity center -annotate +0-30 'W' `
  -pointsize 96 -gravity southeast -annotate +52+40 ';)' `
  -depth 8 (Join-Path $icons "icon-512.png")

# -depth 8 matters: tauri-build's resource compiler rejects 16-bit PNG frames
magick (Join-Path $icons "icon-512.png") -depth 8 -define icon:auto-resize=256,128,64,48,32,16 (Join-Path $icons "icon.ico")
Write-Output "icons/icon.ico regenerated"
