# Cómo contribuir

## Ramas

- `main` está protegido; no se hace push directo.
- Una rama por slice o feature: `slice/05-synthesis`, `feat/voice-trim`, `fix/...`.
- Los spikes van en `spike/<tema>` y no se mergean si no se convierten en producto.

## Commits

Usamos Conventional Commits:

```
feat(voices): guardar consentimiento al crear una voz
fix(engine): reiniciar el sidecar tras un crash
docs(adr): decisión del motor
```

## Pull requests

- Título y descripción claros.
- Tests y CI en verde.
- Demo (captura o vídeo corto) para cambios de UI.
- Un reviewer aprueba antes del squash merge.
- El PR debe indicar el slice y los criterios de aceptación cumplidos.

## Calidad

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

(Estos comandos se activarán cuando exista el workspace en el Slice 1.)

## Licencias

- Código: Apache-2.0.
- No se commitean pesos de modelos.
- Los avisos de terceros van en `THIRD_PARTY_NOTICES.md`.
