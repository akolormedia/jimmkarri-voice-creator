#!/bin/bash
# Instala un engine pack de desarrollo desde un venv MLX existente.
# Uso: ./scripts/install_engine_dev.sh /ruta/al/venv
set -euo pipefail
VENV="${1:-/tmp/mlx-omni}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$HOME/Library/Application Support/com.lukuma.voicecreator/engine"

if [ ! -x "$VENV/bin/python" ]; then
  echo "No encontré $VENV/bin/python" >&2
  exit 1
fi

echo "Copiando runtime a $DEST …"
mkdir -p "$(dirname "$DEST")"
rm -rf "$DEST"
ditto "$VENV" "$DEST"
cp "$ROOT/engine/server.py" "$DEST/server.py"
cp "$ROOT/engine/VERSION" "$DEST/VERSION"
"$DEST/bin/python" -c "import mlx_audio; print('engine pack listo')"
