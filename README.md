# Jimmkarri Voice Creator

Aplicación de escritorio para macOS Apple Silicon para clonar y diseñar voces con
[OmniVoice](https://github.com/k2-fsa/OmniVoice): local, offline y ligera.

> **Estado:** Spike 0 (selección de motor). La app aún no se ha implementado.

## Stack

- **Core:** Rust + Tauri 2
- **UI:** Leptos 0.8 + Tailwind CSS + `leptos-shadcn-ui` + iconos Lucide
- **Motor:** sidecar intercambiable
  - `omnivoice-rs` (Rust/Candle/Metal) — candidato principal
  - MLX-Audio (Python/MLX) — fallback Apple Silicon
- **Datos:** SQLite + WAV en disco
- **Recursos:** `macmon` + `sysinfo`

## Licencias

- El código de esta app es **Apache-2.0**.
- Los pesos de OmniVoice son **CC-BY-NC** (no comercial) según el propio modelo.
  La app muestra y exige aceptar estos términos antes de descargar/usar el modelo.

## Estructura

```
docs/        Plan, ADRs y documentación
spike/       Spike 0: comparativa de motores (no forma parte del producto)
```

## Desarrollo

El flujo de ramas y los slices están en [`PLAN.md`](PLAN.md) y
[`CONTRIBUTING.md`](CONTRIBUTING.md).

## Scripts

Pendiente de crear el workspace Tauri (Slice 1).
