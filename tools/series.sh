#!/usr/bin/env bash
# Renders one preset at several frame counts and tiles the lower part into one contact image.
# Usage: tools/series.sh <preset> <tag> <frame> [frame...]
preset="$1"; tag="$2"; shift 2
mkdir -p "shots/$tag"
files=()
for frame in "$@"; do
	./target/release/saltbound.exe --no-validation --quality ultra --preset "$preset" --frames "$frame" --screenshot "shots/$tag/${preset}_$frame.png" 2>&1 | grep -i "error\|panic"
	files+=("shots/$tag/${preset}_$frame.png")
done
inputs=(); filters=""; index=0
for file in "${files[@]}"; do
	inputs+=(-i "$file")
	filters+="[$index:v]crop=1920:560:0:480,scale=960:-1[v$index];"
	index=$((index+1))
done
stack=""; for ((i=0;i<index;i++)); do stack+="[v$i]"; done
ffmpeg -v error -y "${inputs[@]}" -filter_complex "${filters}${stack}vstack=inputs=$index" -frames:v 1 "shots/$tag/${preset}_series.jpg"
