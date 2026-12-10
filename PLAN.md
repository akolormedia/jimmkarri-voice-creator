# Jimmkarri Voice Creator — Plan de implementación v1

## Decisiones cerradas

| Tema | Decisión |
|---|---|
| Licencia de la app | Apache-2.0 (open source) |
| Licencia del modelo | CC-BY-NC (no comercial), aceptada en onboarding |
| Plataforma | macOS Apple Silicon únicamente en v1 |
| UI | Tauri 2 + Leptos 0.8 + Tailwind + `leptos-shadcn-ui` |
| Motor | Spike Rust (`omnivoice-rs`) vs MLX-Audio; sidecar intercambiable |
| Historial | Solo audios finales, sin filtros por defecto |
| Panel lateral | Tabs **Voces** e **Historial** |
| Tema | Oscuro por defecto, claro opcional |
| ASR | Automático con `whisper-rs` (GGUF), transcripción editable |
| Formatos | WAV + M4A nativo; MP3 con ffmpeg opcional |
| Recursos | CPU/GPU/RAM siempre visibles (`macmon` + `sysinfo`) |
| Red | Offline tras la descarga de modelos; sin telemetría |
| Idiomas de UI | Español e inglés |
| Git | `main` protegido, una rama por slice, PR + aprobación, squash |

## Arquitectura

```
Tauri 2 (Rust)
├── UI Leptos (CSR + WASM)
├── Core: proyectos, voces, historial, ajustes, SQLite
├── Model Manager: descarga reanudable, checksum, reuso de caché HF
├── Engine Manager: sidecar, /health, logs, reinicio
├── Grabación nativa: cpal + hound + rubato
└── Recursos: macmon + sysinfo
```

El motor se comunica por HTTP local con un protocolo estable:
`/health`, `/v1/models`, `/v1/audio/speech`, `/cancel`.

## Spike 0 — motor

Rama `spike/backend`, timebox 2 días. Candidatos:

1. `omnivoice-rs` con Metal (Candle).
2. MLX-Audio con `mlx-community/OmniVoice-bf16`.
3. PyTorch/MPS actual solo como referencia.

Criterios: inteligibilidad, RTF ≤ 1.0 a 32 pasos (ideal ≤ 0.5), RAM, arranque,
tamaño, voz clonada/diseñada, idioma y regeneración. Resultado en
`docs/adr/0001-backend-spike.md`.

## Slices

| Slice | Rama | Alcance |
|---|---|---|
| 0 | `spike/backend` | Comparativa de motores + ADR |
| 1 | `slice/01-foundation` | Workspace, Tauri+Leptos, shadcn, CI, shell, mock engine |
| 2 | `slice/02-onboarding-models` | Términos, onboarding, Model Manager, reuso de caché |
| 3 | `slice/03-engine` | Sidecar, health, logs, reinicio, cancelación |
| 4 | `slice/04-voices` | Grabación, recorte, transcripción, consentimiento, CRUD |
| 5 | `slice/05-synthesis` | Editor, idioma, sliders, generación, reproducción |
| 6 | `slice/06-history` | Historial de finales, reproducir/borrar/reveal/reuse |
| 7 | `slice/07-segments` | Segmentación, regenerar, reordenar, merge, export |
| 8 | `slice/08-eta` | Calibración, ETA por segmento/total, progreso |
| 9 | `slice/09-monitor` | CPU/GPU/RAM, estado del motor, temperaturas |
| 10 | `slice/10-settings` | Modelos, motor, audio, apariencia, legal, logs |
| 11 | `slice/11-packaging` | DMG, notarización, updater, QA |

Cada slice requiere tests, demo y aprobación antes del merge.

## UX

- Barra superior: proyecto, idioma, ETA, estado del motor, recursos, ajustes.
- Panel lateral: **Voces** e **Historial**.
- Editor central con texto, idioma, segmentos y barra inferior.
- Sliders precisos:
  - Velocidad 0.5–2.0 (paso 0.01)
  - Pasos 4–64 (paso 1)
  - Guidance 0–4 (paso 0.1)
  - Avanzado: denoise, preprocess/postprocess, duración, t_shift,
    layer_penalty, position/class temperature, chunk.
  - Presets Rápido / Normal / Alta.
- Segmentación automática de 6–12 s por segmento, con regeneración individual,
  bloqueo, reordenación y merge final.
- ETA por calibración (16/32 pasos) + EWMA por generación real.
- Historial de finales: `fecha · título o primeras líneas · voz · idioma · duración`.

## Legal

Onboarding bloqueante: licencia CC-BY-NC, uso ético y consentimiento de voz.
Se guarda versión, fecha y hash; se re-acepta al cambiar los términos. Cada voz
requiere confirmación de permiso.

## Git

`main` protegido. Ramas `slice/NN-...`, `spike/...`, `fix/...`. Conventional
commits. PR + CI verde + aprobación. Squash merge. ADRs para decisiones.
