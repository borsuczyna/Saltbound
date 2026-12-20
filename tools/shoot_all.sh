#!/usr/bin/env bash
# One run of the application renders every preset into shots/<tag>/<preset>.png.
# Usage: tools/shoot_all.sh <tag> [exe] [quality]
tag="${1:-current}"
exe="${2:-./target/release/saltbound.exe}"
quality="${3:-ultra}"
"$exe" --no-validation --quality "$quality" --shoot-all "shots/$tag" 2>&1 | grep -v "^screenshot saved"
ls "shots/$tag"
