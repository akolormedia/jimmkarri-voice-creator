# Jimmkarri Voice Creator — Plan de implementación v1

## Decisiones cerradas

| Tema | Decisión |
|---|---|
| Licencia de la app | Apache-2.0 (open source) |
| Licencia del modelo | CC-BY-NC (no comercial), aceptada en onboarding |
| Plataforma | macOS Apple Silicon únicamente en v1 |
| UI | Tauri 2 + Leptos 0.8 + Tailwind 4 + tokens shadcn (componentes propios; `leptos-shadcn-ui` opcional por componente) |
| Motor | **MLX-Audio** (sidecar), elegido tras el Spike 0 |
| Historial | Solo audios finales; global y propio por voz (Slice 7) |
| Panel lateral | Tabs **Voces** e **Historial** |
| Tema | Oscuro por defecto, claro opcional |
| ASR | Automático con `whisper-rs` (GGUF), transcripción editable |
| Formatos | WAV + M4A nativo; MP3 con ffmpeg opcional |
| Recursos | CPU/GPU/RAM siempre visibles (`macmon` + `sysinfo`) |
| Red | Offline tras la descarga de modelos; sin telemetría |
| Idiomas de UI | Español e inglés |
| Git | `main` protegido, una rama por slice, PR + aprobación, squash |

## Estado actual

- **Spike 0: completado.** MLX-Audio es el motor; resultados en
  [`docs/adr/0001-backend-spike.md`](docs/adr/0001-backend-spike.md) y
  [`spike/RESULTS.md`](spike/RESULTS.md).
  - MLX RTF ~0.97–1.11 (32 pasos), 2.0 GB RAM, modelo 1.5 GB.
  - Rust/Metal RTF ~6.0–6.2 (descartado para v1); PyTorch ~2.4.
- **Slice 1: mergeado en `main`.** Shell Tauri + Leptos, tema oscuro, tabs
  Voces/Historial, editor, sliders precisos, modal de ajustes, punto de estado
  del motor, recursos mock, comando `engine_status` y CI.
- **Slice 2: mergeado en `main`.** Onboarding de 4 pasos, términos CC-BY-NC
  persistentes, detección/reuso del caché de HuggingFace, descarga reanudable
  con SHA-256, estado real del modelo en Ajustes.
- **Slice 3: mergeado en `main`.** Sidecar MLX real, health/logs/restart,
  watchdog, síntesis real (voz automática y diseño) y reproductor de audio.
- **Slice 4: mergeado en `main`.** Voces reales: grabación o importación,
  recorte a 10 s, ASR Qwen3, consentimiento, biblioteca persistente, borrado y
  clonación real desde Crear.
- **Slice 5: mergeado en `main`.** Historial real de audios finales (guardar,
  reproducir, reusar, revelar, borrar) y gestor del modelo ASR (instalar/reusar
  caché/borrar) para transcripción offline.
- **Slice 6: implementado, pendiente de aprobación.** Segmentación automática,
  generación por segmento, regeneración, reordenación, unión WAV y exportación.
- **Siguiente:** Slice 7 — historial propio por voz (global + “Esta voz”).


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

## Spike 0 — motor (completado)

Rama `spike/backend`, timebox 2 días. Candidatos:

1. `omnivoice-rs` con Metal (Candle).
2. MLX-Audio con `mlx-community/OmniVoice-bf16`.
3. PyTorch/MPS actual solo como referencia.

Resultado: **MLX-Audio**. Es el único dentro del objetivo RTF ≤ 1.0
(~0.97–1.11 a 32 pasos), con 2.0 GB de RAM y 1.5 GB de pesos. Rust/Metal
(~6× tiempo real) y PyTorch (~2.4×) quedan descartados para producción.
Detalle completo en [`docs/adr/0001-backend-spike.md`](docs/adr/0001-backend-spike.md).

## Slices

| Slice | Rama | Alcance | Estado |
|---|---|---|---|
| 0 | `spike/backend` | Comparativa de motores + ADR | ✅ mergeado en `main` |
| 1 | `slice/01-foundation` | Workspace, Tauri+Leptos, Tailwind, CI, shell, mock engine | ✅ mergeado en `main` |
| 2 | `slice/02-onboarding-models` | Términos, onboarding, Model Manager, reuso de caché | ✅ mergeado en `main` |
| 3 | `slice/03-engine` | Sidecar, health, logs, reinicio, síntesis real | ✅ mergeado en `main` |
| 4 | `slice/04-voices` | Grabación, importación, recorte, ASR, consentimiento, CRUD, clonación | ✅ mergeado en `main` |
| 5 | `slice/05-history` | Historial real + gestor del modelo ASR offline | ✅ mergeado en `main` |
| 6 | `slice/06-segments` | Segmentación, regenerar, reordenar, merge, export | 🚧 en revisión |
| 7 | `slice/07-voice-history` | Historial propio por voz (global + “Esta voz”) | Siguiente |
| 8 | `slice/08-eta` | Calibración, ETA por segmento/total, progreso | Planeado |
| 9 | `slice/09-monitor` | CPU/GPU/RAM, estado del motor, temperaturas | Planeado |
| 10 | `slice/10-settings` | Modelos (TTS+ASR), motor, audio, apariencia, legal, logs | Planeado |
| 11 | `slice/11-packaging` | DMG, notarización, updater del engine/ASR, QA | Planeado |

Cada slice requiere tests, demo y aprobación antes del merge.

## Slice 1 — entregado

- Tauri 2 + Leptos 0.8 CSR + Trunk (sin Node), Tailwind 4 standalone.
- Shell: barra superior, tabs Crear/Diseñar, panel lateral Voces/Historial,
  editor, barra inferior y modal de ajustes.
- UI minimalista oscura con tokens shadcn, sliders precisos y presets.
- Estado del motor por comando Tauri `engine_status`; fallback mock en navegador.
- Recursos CPU/GPU/RAM mock (el monitor real llega en el Slice 9).
- Comando `cargo tauri dev` y build `--debug --no-bundle` funcionando.
- CI: fmt, clippy (core/UI wasm/Tauri), build de UI y tests de core.

Limitaciones conocidas de este slice:

- No hay motor real ni audio; “Sintetizar” es una simulación visual.
- Los modelos y los recursos son datos mock.
- No hay onboarding ni aceptación de términos.
- El historial es una lista de ejemplo.

## Slice 2 — entregado

- Onboarding de 4 pasos: bienvenida, términos, modelo y listo.
- Términos CC-BY-NC + uso ético + consentimiento de voz; versionados, guardados
  en `settings.json` y exigidos por el backend antes de descargar/completar.
- Model Manager:
  - detección del snapshot en `~/.cache/huggingface/hub` (respeta
    `HF_HUB_CACHE`/`HF_HOME`) y botón “Usar este modelo”;
  - descarga a `~/Library/Application Support/com.jimmkarri.voicecreator/models`
    con `.part`, HTTP Range, tamaños exactos de la API HF y verificación
    **SHA-256** de los pesos grandes;
  - barra de progreso y estado en el onboarding.
- Ajustes: estado real del modelo, tamaño, ruta, términos, abrir carpeta,
  reabrir onboarding y quitar copia gestionada.
- Fallback mock en navegador para recorrer el onboarding sin Tauri.
- Tests de `verify_model_dir`, `dir_size` y detección cached/installed.

Limitaciones:

- El runtime MLX (engine pack) aún no se descarga; llega en el Slice 3.
- La descarga completa por red no se ha ejecutado end-to-end en este slice;
  sí la detección/reuso del caché real. Se validará con el engine pack.



## UX

- Barra superior: proyecto, idioma, ETA, estado del motor, recursos, ajustes.
- Panel lateral: **Voces** e **Historial**.
- **Historial por voz (Slice 7):** cada voz guarda y muestra sus propios audios
  finales; el panel ofrece “Todos” y “Esta voz”. Los audios de una voz eliminada
  se conservan en el historial global marcados como “voz eliminada”. La tabla
  `HistoryEntry` ya guarda `voice_id`, así que no hace falta migrar los audios.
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

## Slice 3 — entregado

- Sidecar MLX (`engine/server.py`):
  - carga única del modelo, `/health` y `/generate`;
  - generación serializada; respuesta WAV en base64;
  - watchdog del proceso padre para no dejar huérfanos.
- Manager Tauri:
  - arranque al completar onboarding o al iniciar con onboarding hecho;
  - estados Stopped/Starting/Ready/Generating/Error;
  - logs en `Application Support/.../logs/engine.log`;
  - reinicio, “Probar motor” y parada al salir.
- Síntesis real en Crear/Diseñar: idioma, pasos y guidance; reproductor nativo
  inline. La prueba real generó 2.8 s con 8 pasos y se reprodujo en la app.
- Engine pack de desarrollo:
  `./scripts/install_engine_dev.sh /tmp/mlx-omni` (el instalador de producción
  llegará con el empaquetado).
- Documentación: `docs/adr/0003-engine-protocol.md` y `engine/README.md`.

Limitaciones:

- La clonación real de voces llega en el Slice 4; ahora usa voz automática o
  diseño.
- El slider de velocidad aún no modifica la duración; se conectará en un slice posterior.
- La segmentación/ETA son previews hasta los Slice 7–8.
- El engine pack no se instala solo en el onboarding todavía (script de dev).

## Slice 4 — entregado

- **Biblioteca de voces** en `Application Support/.../voices`:
  - grabación con micrófono o importación WAV/MP3/M4A/FLAC;
  - conversión a mono 24 kHz y recorte automático a 10 s;
  - transcripción automática con Qwen3-ASR 0.6B (8-bit);
  - consentimiento obligatorio por voz;
  - selección, muestra de la referencia y borrado con confirmación propia.
- **Clonación real**: Crear envía `ref_audio` + `ref_text` al sidecar MLX; la
  prueba real generó 5.5 s con 32 pasos y el ASR del resultado coincidió con el
  texto (≈0.95).
- **Endpoint** `POST /voice/prepare` en el sidecar para decodificar, recortar y
  transcribir.
- **Micrófono** declarado en `Info.plist`; errores claros si falta micrófono o
  se deniega el permiso.
- Documentación: `docs/adr/0004-voices.md`.

Limitaciones:

- El ASR (~960 MB) se descarga en la primera transcripción; su gestor llega en
  el Slice 5.
- El recorte es automático; el editor de onda manual queda para un slice
  posterior.
- Este Mac mini no tiene micrófono de entrada: grabación implementada, pero la
  ruta verificada end-to-end fue la importación.
- Historial, segmentos y ETA siguen siendo previews.

## Slice 5 — entregado

- **Historial real** en `Application Support/.../history`:
  - cada síntesis final de Crear/Diseñar se guarda automáticamente como WAV con
    título, texto completo, voz, idioma, pasos, guidance y duración;
  - lista en el panel lateral con fecha local, reproductor nativo, **Reusar**
    (texto, idioma, pasos, guidance y voz original), **Revelar** en Finder y
    borrado con confirmación propia;
  - “Probar motor” no contamina el historial.
- **Gestor del ASR**:
  - Qwen3 ASR 0.6B (Apache-2.0, ~1 GB) visible en Ajustes con estado y ruta;
  - descarga reanudable con Range, tamaños exactos y SHA-256;
  - reutiliza el caché de HuggingFace o instala una copia gestionada;
  - el sidecar recibe `--asr <ruta>`; con el modelo instalado o en caché la
    transcripción automática funciona **offline**;
  - sin ASR se puede escribir la transcripción manualmente.
- Pruebas reales:
  - historial guardó 4.2 s y 4.6 s con voz clonada; reproducción, reuso y
    borrado verificados;
  - instalación ASR real de 964 MB con progreso y borrado posterior;
  - engine arrancó con `--asr` apuntando primero al caché y luego a la copia
    gestionada.
- Documentación: `docs/adr/0005-history.md` y `docs/adr/0006-asr-model.md`.

Limitaciones:

- El ASR es opcional; el onboarding sigue descargando solo los pesos TTS.
- El historial es una lista global; el historial propio por voz llega en el
  Slice 7.
- El recorte sigue siendo automático y el slider de velocidad aún no afecta a
  la duración.

## Slice 7 — historial por voz (planeado)

- Cada voz de la biblioteca tendrá su propio historial de audios finales.
- El panel Historial mostrará dos vistas: **Todos** (global) y **Esta voz**
  (filtrada por el `voice_id` seleccionado).
- Al seleccionar una voz en el panel Voces, su historial quedará a un clic.
- Los audios generados con voz automática o diseñada seguirán en el historial
  global.
- Al borrar una voz, sus audios se conservarán en el historial global marcados
  como pertenecientes a una voz eliminada; se podrá borrar el historial de esa
  voz por separado.
- No requiere migración: `HistoryEntry.voice_id` ya se guarda desde el Slice 5.

## Slice 6 — entregado

- **Segmentación automática**: saltos de línea, finales de frase y párrafos
  largos se convierten en unidades de generación.
- **Generación por segmento** con la voz seleccionada:
  - estado y progreso por segmento, con reproductor nativo;
  - **Regenerar** solo ese segmento;
  - **Subir/Bajar** reordena y sincroniza el texto del editor;
  - editar el texto invalida el audio; cambiar voz o idioma lo limpia.
- **Unión en Rust** (`hound`) con validación de frecuencia/canales, un WAV final
  y una sola entrada de historial. Tras regenerar o reordenar, el botón pasa a
  **Unir y guardar**.
- **Exportación** del WAV final a `~/Downloads` con nombre seguro y sin
  sobrescribir; disponible en Crear y Diseñar.
- Pruebas reales:
  - texto de 2 segmentos → dos generaciones + unión de 8.1 s;
  - regeneración del segmento 2 y nueva unión;
  - reordenación (texto invertido), unión y nueva entrada de historial;
  - export a `~/Downloads/…wav`;
  - tests unitarios de unión WAV, frecuencias incompatibles y nombres seguros.
- Documentación: `docs/adr/0007-segments.md`.

Limitaciones:

- Los segmentos no se persisten individualmente; el historial guarda el WAV
  unido.
- La reordenación actualiza el texto, pero no hay drag-and-drop ni edición
  manual de segmentos.
- La exportación va siempre a Descargas; el diálogo nativo llegará con el
  empaquetado.
