#!/bin/bash
# Genera una referencia de voz en español de ~8 s para el spike.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$(dirname "$HERE")/artifacts"
mkdir -p "$OUT"

say -v Paulina -r 175 -o "$OUT/ref.aiff" \
  "Hola, me llamo Paulina. Estoy grabando una muestra de mi voz para probar la clonación con inteligencia artificial."
afconvert -f WAVE -d LEI16@24000 -c 1 "$OUT/ref.aiff" "$OUT/ref.wav"
ffmpeg -hide_banner -loglevel error -y -i "$OUT/ref.wav" -t 8 \
  -af "afade=t=out:st=7.8:d=0.2" "$OUT/ref8.wav"
afinfo "$OUT/ref8.wav" | grep duration
