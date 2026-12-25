#!/bin/sh
# The French word list of the Snowball project and its published stems (BSD licence).
set -eu
commit=349520d63565a72d7255f9afb487414230acd4eb
mkdir -p data/snowball
for file in voc output; do
  curl -fsSL --retry 5 -o "data/snowball/$file.txt" \
    "https://raw.githubusercontent.com/snowballstem/snowball-data/$commit/french/$file.txt"
done
