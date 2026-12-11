# Lukuma Voice Creator — Release macOS

> **Alpha actual:** `0.1.0-alpha.1`. El icono lúcuma es provisional.

## Requisitos

- macOS Apple Silicon con Xcode Command Line Tools.
- Rust stable, `cargo-tauri`, Trunk y Tailwind standalone.
- Certificado **Developer ID Application** en el llavero (para distribución).
- Credenciales de notarización: `APPLE_ID` + `APPLE_TEAM_ID` + contraseña
  específica de app, o un perfil de `notarytool`.

## Build local

```bash
cargo tauri build --bundles app,dmg
```

Artefactos:

- `src-tauri/target/release/bundle/macos/Lukuma Voice Creator.app`
- `src-tauri/target/release/bundle/dmg/Lukuma Voice Creator_0.1.0-alpha.1_aarch64.dmg`

El DMG usa `src-tauri/dmg/background.png` (660×400) y coloca la app y
Aplicaciones a ambos lados.

## Firma y notarización

```bash
APPLE_SIGNING_IDENTITY="Developer ID Application: Akolormedia (TEAMID)" \
APPLE_ID="you@example.com" APPLE_TEAM_ID="TEAMID" \
APPLE_PASSWORD="xxxx-xxxx-xxxx-xxxx" NOTARIZE=1 \
./scripts/release_macos.sh
```

O con un perfil guardado:

```bash
APPLE_SIGNING_IDENTITY="Developer ID Application: Akolormedia (TEAMID)" \
NOTARY_PROFILE="lukuma-notary" NOTARIZE=1 ./scripts/release_macos.sh
```

El script:

1. compila `.app` y `.dmg`;
2. verifica la firma con `codesign`;
3. notariza la app, la staple y reconstruye el DMG;
4. notariza/staplea el DMG;
5. imprime SHA-256.

`hardenedRuntime` y `src-tauri/entitlements.plist` están activos. El
entitlement de audio permite grabar referencias; el JIT lo usa WebKit.

## Engine pack

El runtime MLX no se embebe en el `.app` (pesa cientos de MB y depende de
Python). Se distribuye como **engine pack**:

```bash
./scripts/install_engine_dev.sh /ruta/al/venv
```

Para actualizar un equipo, entrega una carpeta con `bin/python`, `server.py` y
`VERSION`; en la app: **Ajustes → Motor → Instalar/actualizar engine pack…**. El backend
valida, copia a Application Support con rollback y reinicia el motor.

Los packs de modelos OmniVoice/ASR se importan desde **Ajustes → Modelos →
Packs locales**.

## QA antes de publicar

- [ ] `cargo fmt --check`, `cargo clippy -D warnings`, tests.
- [ ] Build release y `codesign --verify --deep --strict`.
- [ ] `spctl -a -vv "Lukuma Voice Creator.app"` aceptado.
- [ ] `xcrun stapler validate` del DMG.
- [ ] Onboarding con app data limpia (respaldar antes).
- [ ] Permiso de micrófono, grabar/importar referencia, ASR.
- [ ] Síntesis, segmentos, ETA y calibración.
- [ ] Proyecto PLF-A, timeline, preview y export.
- [ ] Importar un pack de modelo y un engine pack.
- [ ] Tema claro/oscuro, carpeta de exportación y logs.
- [ ] Desinstalar arrastrando a Papelera y confirmar que los datos de usuario
      quedan en Application Support (no se borran solos).

## Limitaciones conocidas

- El engine pack se distribuye aparte; el `.app` no incluye MLX/Python.
- La firma/notarización requiere un certificado y credenciales del mantenedor.
- No hay updater remoto automático de la app en este slice; engine y modelos se
  actualizan desde packs locales.
