#!/usr/bin/env bash
# Build (release) and take single-preset screenshots: tools/shot.sh <tag> <preset>...
tag="$1"; shift
cargo build --release 2>&1 | grep -E "^error|glsl|panicked" 
mkdir -p "shots/$tag"
for preset in "$@"; do
	./target/release/saltbound.exe --no-validation --quality ultra --preset "$preset" --screenshot "shots/$tag/$preset.png" 2>&1 | grep -iE "error|panic"
done
