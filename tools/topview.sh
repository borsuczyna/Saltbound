#!/usr/bin/env bash
# Sim-state top view around the spawn point. Usage: tools/topview.sh <tag> <debugMode> <frame> [height]
tag="$1"; mode="$2"; frame="$3"; height="${4:-30}"
mkdir -p shots/top
./target/release/saltbound.exe --no-validation --quality ultra --debug "$mode" --frames "$frame" --fly \
	--pos "-32,$height,23" --look "0,-89" --screenshot "shots/top/$tag.png" 2>&1 | grep -i "panic\|unknown"
