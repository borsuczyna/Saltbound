#!/usr/bin/env bash
# Crop a region at native resolution (optionally scaled): tools/crop.sh in.png out.png x y w h [scale]
ffmpeg -v error -y -i "$1" -vf "crop=$5:$6:$3:$4,scale=iw*${7:-1}:-1:flags=neighbor" "$2"
