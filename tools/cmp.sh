#!/usr/bin/env bash
# Like compare.sh but forces both inputs to 960x540 so odd window sizes still work.
ffmpeg -v error -y -i "$1" -i "$2" -filter_complex "[0:v]scale=960:540[a];[1:v]scale=960:540[b];[a][b]hstack" -frames:v 1 "$3"
