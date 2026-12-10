#!/bin/sh
set -eu
cd "$(dirname "$0")"
TAILWIND="${TAILWIND:-$HOME/.local/bin/tailwindcss}"
if [ ! -x "$TAILWIND" ]; then
  TAILWIND="tailwindcss"
fi
"$TAILWIND" -i styles/tailwind.css -o styles/generated.css --minify
