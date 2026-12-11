#!/bin/bash
# Build, sign and optionally notarize the macOS release.
#
# Unsigned build:
#   ./scripts/release_macos.sh
#
# Developer ID + notarization:
#   APPLE_SIGNING_IDENTITY="Developer ID Application: ..." \
#   APPLE_ID="you@example.com" APPLE_TEAM_ID="TEAMID" \
#   APPLE_PASSWORD="app-specific-password" NOTARIZE=1 \
#   ./scripts/release_macos.sh
#
# Or use a notarytool keychain profile:
#   APPLE_SIGNING_IDENTITY="Developer ID Application: ..." \
#   NOTARY_PROFILE="lukuma-notary" NOTARIZE=1 ./scripts/release_macos.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(python3 -c "import json; print(json.load(open('src-tauri/tauri.conf.json'))['version'])")"
APP="src-tauri/target/release/bundle/macos/Lukuma Voice Creator.app"
DMG_DIR="src-tauri/target/release/bundle/dmg"

echo "==> Lukuma Voice Creator $VERSION"
if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "==> Firma: $APPLE_SIGNING_IDENTITY"
else
  echo "==> Sin APPLE_SIGNING_IDENTITY: build sin firma Developer ID"
fi

cargo tauri build --bundles app,dmg

if [[ ! -d "$APP" ]]; then
  echo "No encontré $APP" >&2
  exit 1
fi

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "==> Verificando firma"
  codesign --verify --deep --strict --verbose=2 "$APP"
  codesign -dv --verbose=4 "$APP" 2>&1 | sed -n '1,12p'
fi

if [[ "${NOTARIZE:-0}" == "1" ]]; then
  if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    NOTARY_ARGS=(--keychain-profile "$NOTARY_PROFILE")
  elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_PASSWORD:-}" ]]; then
    NOTARY_ARGS=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_PASSWORD")
  else
    echo "NOTARIZE=1 requiere NOTARY_PROFILE o APPLE_ID/APPLE_TEAM_ID/APPLE_PASSWORD." >&2
    exit 1
  fi

  echo "==> Notarizando app"
  ZIP="$(mktemp -t lukuma-app).zip"
  ditto -c -k --keepParent "$APP" "$ZIP"
  xcrun notarytool submit "$ZIP" "${NOTARY_ARGS[@]}" --wait
  xcrun stapler staple "$APP"
  rm -f "$ZIP"

  echo "==> Reconstruyendo DMG con la app stapleada"
  cargo tauri bundle --bundles dmg

  DMG="$(ls -1t "$DMG_DIR"/*.dmg | head -1)"
  echo "==> Notarizando DMG: $DMG"
  xcrun notarytool submit "$DMG" "${NOTARY_ARGS[@]}" --wait
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
fi

DMG="$(ls -1t "$DMG_DIR"/*.dmg | head -1)"
echo
echo "==> Artefactos"
echo "App:  $APP"
echo "DMG:  $DMG"
echo "SHA256: $(shasum -a 256 "$DMG" | awk '{print $1}')"
