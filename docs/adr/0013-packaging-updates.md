# ADR-013 — Packaging, firma y actualización de packs

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

El `.app` y el `.dmg` se generaban con Tauri, pero faltaba el acabado de
distribución: fondo de DMG, hardened runtime/entitlements, notarización,
verificación y una ruta para actualizar el runtime MLX y los modelos sin
reinstalar la app. El runtime MLX es un venv de Python de cientos de MB y no
tiene sentido embeberlo en cada build.

## Decisión

- **Bundle macOS**:
  - `minimumSystemVersion` 13.5, `hardenedRuntime: true`;
  - `entitlements.plist` con audio-input y allow-jit;
  - DMG 660×400 con fondo propio, app a la izquierda y Aplicaciones a la derecha.
- **Release script** (`scripts/release_macos.sh`):
  - build `app,dmg`;
  - verificación de firma;
  - notarización opcional de app y DMG con `notarytool`/`stapler`;
  - salida con SHA-256.
- **Engine pack separado**:
  - carpeta con `bin/python`, `server.py` y `VERSION`;
  - `import_engine_pack` valida, copia con rollback y reinicia el motor;
  - se actualiza desde Ajustes → Motor.
- **Packs de modelos** (Slice 13): importación local validada de OmniVoice/ASR.
- **Sin updater remoto automático de la app**: se documenta como limitación;
  actualizar la app es descargar el DMG nuevo.

## Consecuencias

- El `.app` es pequeño y el engine se puede actualizar por separado.
- La firma y notarización necesitan certificado/credenciales fuera del repo; el
  script falla de forma explícita si se piden sin ellos.
- El engine pack no está firmado individualmente; se instala dentro de la app
  data y se valida por layout, no por checksum.
- El DMG contiene la app stapleada tras reconstruirlo, y luego se notariza el
  propio DMG.
- La distribución sigue siendo manual; un updater remoto queda para una versión
  posterior.

## Alternativas descartadas

- **Incluir MLX/Python en el bundle:** tamaño, arquitectura y actualizaciones
  frecuentes del runtime; mejor como pack separado.
- **Tauri updater con endpoint remoto:** requiere hosting, claves y un canal de
  releases; fuera del alcance.
- **Firma ad-hoc:** permite probar localmente, pero no distribuir sin Gatekeeper.
