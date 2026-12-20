#!/usr/bin/env bash
# Side by side: reference frame (left) vs engine screenshot (right) -> out.jpg
# Usage: tools/compare.sh <reference.jpg> <screenshot.png> <out.jpg>
ffmpeg -v error -y -i "$1" -i "$2" -filter_complex "[0:v]scale=960:-1[a];[1:v]scale=960:-1[b];[a][b]hstack" -frames:v 1 "$3"
