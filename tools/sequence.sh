#!/usr/bin/env bash
# Renders one preset as a timed sequence (one run) and tiles it into a contact sheet.
# Usage: tools/sequence.sh <preset> <tag> <first frame> <every N frames> <count> [extra args...]
preset="$1"; tag="$2"; first="$3"; every="$4"; count="$5"; shift 5
mkdir -p "shots/$tag"
./target/release/saltbound.exe --no-validation --quality ultra --preset "$preset" --frames "$first" \
	--every "$every" --count "$count" --screenshot "shots/$tag/$preset.png" "$@" 2>&1 | grep -iE "error|panic"
frames=$(mktemp -d)
index=0
for file in shots/$tag/${preset}_[0-9]*.png; do
	cp "$file" "$frames/$(printf %03d $index).png"
	index=$((index + 1))
done
columns=3
rows=$(( (index + columns - 1) / columns ))
ffmpeg -v error -y -i "$frames/%03d.png" -vf "scale=640:360,setsar=1,tile=${columns}x${rows}" -frames:v 1 "shots/$tag/${preset}_sheet.jpg"
rm -rf "$frames"
echo "shots/$tag/${preset}_sheet.jpg"
