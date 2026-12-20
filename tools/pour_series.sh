#!/usr/bin/env bash
# Renders one preset once and saves several frames of it (SALTBOUND_SHOT_SERIES), then tiles
# them into a contact sheet: tools/pour_series.sh <preset> <tag> <crop w:h:x:y> <frame>...
preset="$1"; tag="$2"; crop="$3"; shift 3
mkdir -p "shots/$tag"
frames=$(IFS=,; echo "$*")
last="${@: -1}"
SALTBOUND_SHOT_SERIES="$frames" ./target/release/saltbound.exe --no-validation --quality ultra --preset "$preset" \
	--frames "$last" --screenshot "shots/$tag/$preset.png" 2>&1 | grep -iE "error|panic"
inputs=(); filters=""; index=0
for frame in "$@"; do
	inputs+=(-i "shots/$tag/${preset}_$frame.png")
	filters+="[$index:v]crop=$crop,scale=640:-1,drawtext=text='$frame':x=8:y=8:fontsize=24:fontcolor=yellow[v$index];"
	index=$((index+1))
done
columns=3
rows=$(( (index + columns - 1) / columns ))
row_filters=""; rows_list=""
for ((r=0;r<rows;r++)); do
	row=""
	for ((c=0;c<columns;c++)); do
		i=$((r*columns+c))
		if ((i<index)); then row+="[v$i]"; else row+="[v$((index-1))]"; fi
	done
	row_filters+="${row}hstack=inputs=$columns[r$r];"
	rows_list+="[r$r]"
done
ffmpeg -v error -y "${inputs[@]}" -filter_complex "${filters}${row_filters}${rows_list}vstack=inputs=$rows" -frames:v 1 "shots/$tag/${preset}_series.jpg"
echo "shots/$tag/${preset}_series.jpg"
