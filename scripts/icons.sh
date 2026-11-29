#!/bin/sh
# Regenerate the app icons from app-icon.png, the macOS squircle tile.
# To rebuild app-icon.png from the original artwork (needs Pillow):
#   python3 scripts/icons/make-squircle.py scripts/icons/icon-source.webp app-icon.png
set -e
cd "$(dirname "$0")/.."
bunx tauri icon app-icon.png -o src-tauri/icons >/dev/null 2>&1
# macOS only: drop the Windows, Android and iOS sizes.
cd src-tauri/icons
rm -rf android ios Square*.png StoreLogo.png icon.ico 64x64.png
echo "Icons written to src-tauri/icons"
