#!/bin/bash
# Fetches ffmpeg.exe and ffprobe.exe for Windows, for the video import in Timelines.
#   scripts/fetch-ffmpeg-windows.sh <win64|winarm64> <output folder>
# These are the LGPL builds from https://github.com/BtbN/FFmpeg-Builds (static, no GPL code).
# Needs the GitHub CLI (gh, with GH_TOKEN set) and 7z, as on the GitHub Actions Windows runners.
set -euo pipefail

PLATFORM=${1:?usage: fetch-ffmpeg-windows.sh <win64|winarm64> <output folder>}
OUT=${2:?usage: fetch-ffmpeg-windows.sh <win64|winarm64> <output folder>}
BRANCH=7.1   # the FFmpeg release series; BtbN rebuilds it as fixes land

mkdir -p "$OUT"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
NAME="ffmpeg-n${BRANCH}-latest-${PLATFORM}-lgpl-${BRANCH}.zip"
echo "Fetching $NAME..."
gh release download latest --repo BtbN/FFmpeg-Builds --pattern "$NAME" --dir "$WORK"
7z x -y -o"$WORK/x" "$WORK/$NAME" > /dev/null
BIN=$(dirname "$(find "$WORK/x" -name ffmpeg.exe | head -1)")
cp "$BIN/ffmpeg.exe" "$BIN/ffprobe.exe" "$OUT/"
LIC=$(find "$WORK/x" -maxdepth 2 -iname 'LICENSE*' | head -1)
[[ -n "$LIC" ]] && cp "$LIC" "$OUT/FFMPEG-LICENSE.txt"
cat "$WORK/x"/*/BUILDINFO* > "$OUT/FFMPEG-BUILDINFO.txt" 2>/dev/null || true
ls -l "$OUT"
