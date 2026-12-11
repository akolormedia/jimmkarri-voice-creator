# Lukuma Voice Creator — Plan de implementación v1

## Decisiones cerradas

| Tema | Decisión |
|---|---|
| Licencia de la app | Apache-2.0 (open source) |
| Licencia del modelo | CC-BY-NC (no comercial), aceptada en onboarding |
| Plataforma | macOS Apple Silicon únicamente en v1 |
| UI | Tauri 2 + Leptos 0.8 + Tailwind 4 + tokens shadcn (componentes propios; `leptos-shadcn-ui` opcional por componente) |
| Motor | **MLX-Audio** (sidecar), elegido tras el Spike 0 |
| Voces | **Clonadas** o **diseñadas** (preset/instruct), con nombre e icono de tipo |
| Historial | Global + historial interno por voz; clips/tomas |
| Navegación | **Proyectos** / **Voces**; sidebar Voces/Historial |
| Proyectos | **PLF-A 1.0** (`.plfa`) en `~/Documents/Lukuma Projects` |
| Timeline | Un canal inicial, añadir canales, snapping, fades, gain y trim |
| Formato | **PLF-A 1.0** definido en `akolormedia/plf-spec` |
| Tema | Oscuro por defecto, claro opcional |
| ASR | Qwen3-ASR 0.6B MLX opcional, instalable y offline |
| Formatos | WAV + M4A nativo; MP3 con ffmpeg opcional |
| Recursos | CPU/GPU/RAM reales (`sysinfo` + IOReg) y presión térmica |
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
- **Slice 6: mergeado en `main`.** Segmentación automática, generación por
  segmento, regeneración, reordenación, unión WAV y exportación.
- **Slice 7: mergeado en `main`.** Wizard clonar/diseñar, iconos de tipo,
  perfiles diseñados, historial interno por voz y clips sin unión dentro de la
  voz.
- **Slice 8: mergeado en `main`.** Crate PLF-A, proyectos en Documents, ventana
  Media, importación normalizada, canales y autosave.
- **Rename: mergeado en `main`.** Producto, repo, crates y bundle id renombrados
  a **Lukuma Voice Creator** (`com.lukuma.voicecreator`), con migración
  automática de la app data y los proyectos del bundle anterior.
- **Slice 9: mergeado en `main`.** Edición PLF-A de clips (mover, trim, dividir,
  quitar), snapping a rejilla/bordes, fades, playhead, inspector y preview
  mezclado en Rust con gain, mute y fades.
- **Slice 10: mergeado en `main`.** Generación con voces existentes directamente
  en Media del proyecto (sin historial global), export WAV del mix y zoom
  horizontal del timeline.
- **Slice 11: mergeado en `main`.** Calibración RTF medida por el motor,
  persistencia, ETA por segmento/total y barra de progreso con tiempo restante
  ajustado al ritmo real.
- **Slice 12: mergeado en `main`.** Monitor real de CPU, GPU, RAM y presión
  térmica en la barra superior y en Ajustes, sin datos mock.
- **Slice 13: mergeado en `main`.** Packs locales de modelos, carpeta de
  exportación, logs y tema claro (beta) persistente.
- **Slice 14: mergeado en `main`.** DMG con fondo, hardened runtime, entitlements,
  script de firma/notarización y actualización local del engine pack.
- **Alpha `0.1.0-alpha.1`: en curso.** Versión alpha, icono lúcuma provisional,
  DMG con paleta lúcuma y build release.
- **Siguiente:** QA en un Mac limpio y publicación de la alpha.


## Arquitectura

```
Tauri 2 (Rust)
├── UI Leptos (CSR + WASM)
├── Core: tipos compartidos (voces, clips, historial, ajustes)
├── Voices: perfiles clonados/diseñados + historial filtrado
├── History: clips/tomas, global y por voz
├── Model Manager: descarga reanudable, checksum, caché HF
├── Engine Manager: sidecar, /health, logs, reinicio, ASR
├── Projects (Slice 8+): PLF-A, Media, timeline, mixer
└── Recursos: sysinfo + IOReg + presión térmica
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
| 6 | `slice/06-segments` | Segmentación, regenerar, reordenar, merge, export | ✅ mergeado en `main` |
| 7 | `slice/07-voices` | Wizard clonar/diseñar, iconos, perfiles diseñados, historial por voz, clips | ✅ mergeado en `main` |
| 8 | `slice/08-projects` | PLF-A 1.0, proyectos en Documents, Media, canales | ✅ mergeado en `main` |
| 9 | `slice/9-timeline-interactive` | Mover/recortar/dividir, snapping, fades, playhead, preview | ✅ mergeado en `main` |
| 10 | `slice/10-project-generation` | Generar en proyecto, mixer, export WAV, zoom | ✅ mergeado en `main` |
| 11 | `slice/11-eta-calibration` | Calibración RTF, ETA por segmento/total, progreso | ✅ mergeado en `main` |
| 12 | `slice/12-monitor` | CPU/GPU/RAM reales, presión térmica, estado del motor | ✅ mergeado en `main` |
| 13 | `slice/13-settings-models` | Packs TTS/ASR, carpeta de exportación, tema, logs | ✅ mergeado en `main` |
| 14 | `slice/14-packaging` | DMG, firma/notarización, engine/ASR packs, QA | ✅ mergeado en `main` |
| 15 | `release/0.1.0-alpha.1` | Versión alpha, logo lúcuma, DMG, build release | En revisión |

Cada slice requiere tests, demo y aprobación antes del merge.

## Slice 1 — entregado

- Tauri 2 + Leptos 0.8 CSR + Trunk (sin Node), Tailwind 4 standalone.
- Shell: barra superior, tabs Crear/Diseñar, panel lateral Voces/Historial,
  editor, barra inferior y modal de ajustes.
- UI minimalista oscura con tokens shadcn, sliders precisos y presets.
- Estado del motor por comando Tauri `engine_status`; fallback mock en navegador.
- Recursos CPU/GPU/RAM mock en el Slice 1; el monitor real llega en el Slice 12.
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
  - descarga a `~/Library/Application Support/com.lukuma.voicecreator/models`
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

- Barra superior: **Proyectos / Voces**, estado del motor, recursos y ajustes.
- **Voces**:
  - sidebar **Voces / Historial**;
  - biblioteca con icono de clonada (micrófono) o diseñada (destellos);
  - editor único: texto, idioma, segmentos y barra inferior;
  - historial interno de la voz con reproductor, reusar, revelar y borrar.
- **Nueva voz**: elegir clonar o diseñar, con nombre obligatorio.
  - Clonar: audio, transcripción, consentimiento.
  - Diseñar: preset + atributos (`instruct`), sin audio de referencia.
- Cada generación guarda **clips por segmento** con `batch_id`; no se unen dentro
  de la voz.
- **Proyectos** (Slice 8+):
  - carpeta en `~/Documents/Lukuma Projects/<proyecto>/` con `.plfa` + assets;
  - ventana **Media** con importados, generados y copiados del historial;
  - timeline que inicia con un canal y permite añadir canales;
  - mover, recortar, dividir, borrar, gain, fades, snapping, zoom y playhead;
  - generación dentro del proyecto con voces existentes, solo en Media;
  - mixer/export WAV.
- Sliders precisos:
  - Velocidad 0.5–2.0 (paso 0.01)
  - Pasos 4–64 (paso 1)
  - Guidance 0–4 (paso 0.1)
  - Presets Rápido / Normal / Alta.
- ETA por calibración (16/32 pasos) + EWMA por generación real.
- Historial global: `fecha · título · voz · duración`.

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

## PLF-A 1.0 y proyectos (Slice 8–10)

Formato PLF-A 1.0, extensión `.plfa`, definido en `akolormedia/plf-spec`:

```
PLF-A1.0 proj:MiProyecto dur:12.40 sr:24000 ch:1 ctx:"..."

VOICES:
  V1  nombre:Paulina  kind:cloned  vid:v_123  lang:es

LANES:
  L1  nombre:Voz  gain:1.00  mute:0

CLIPS:
  CLP001  file:assets/clip_001.wav  dur:3.60  sr:24000  ch:1  origin:generated
```

- Plano, ordenado por `i:`, con `VOICES`, `LANES`, `CLIPS` y timeline.
- Tipos híbridos: `VOX`, `DLG`, `MUS`, `AMB`, `SFX`, `AUD`, `TAG`, `USR`.
- `lane:`, `raw:CLIP@in-out`, `gain`, `fade_i`, `fade_o`.
- Proyectos en `~/Documents/Lukuma Projects/<slug>/` con `.plfa` + `assets/`.
- **Media**: todos los assets del proyecto (importados, generados, copiados del
  historial), con audición, búsqueda, uso y borrado si no está en uso.
- **Timeline**: un canal inicial, añadir canales con nombre/gain/mute; mover,
  recortar, dividir, borrar, fades, snapping, zoom y playhead.
- **Generación en proyecto**: solo con voces existentes; el clip se guarda en
  `assets/` y aparece solo en Media, no en historiales.
- **Mixer/export**: mezcla 24 kHz mono en v1, WAV.

## Slice 7 — entregado

- Wizard **Nueva voz** con elección clonar/diseñar y nombre obligatorio.
- Perfiles diseñados con preset + `instruct`, sin `ref.wav`, editables.
- Iconos de tipo (micrófono/destellos) y metadatos `clonada`/`diseñada`.
- Tab **Diseñar** eliminado; el editor de voz usa automáticamente el perfil
  seleccionado.
- **Historial interno por voz** con reproductor, reusar, revelar y borrar; el tab
  global **Historial** se mantiene.
- La generación de voz guarda **cada segmento como clip** con `batch_id`; no hay
  merge dentro de la voz. `audio::merge_wavs` queda para el mixer del proyecto.
- Migración: voces existentes cargan como `cloned`; historial antiguo sigue
  visible y filtrado por `voice_id` cuando existe.
- Audio de diagnóstico del motor en Ajustes.
- Documentación: `docs/adr/0008-voice-kinds.md`.

Limitaciones:

- El agrupado visual por `batch_id` en el historial queda pendiente.
- Proyectos/PLF-A y el timeline son los siguientes slices.
- El recorte manual de referencias y el slider de velocidad siguen pendientes.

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

- El merge de voz se retiró en el Slice 7; el motor `merge_wavs` se reutilizará
  para el mixer del proyecto.
- La reordenación actualiza el texto, pero no hay drag-and-drop ni edición
  manual de segmentos.
- La exportación va siempre a Descargas; el diálogo nativo llegará con el
  empaquetado.

## Slice 8 — entregado

- **Crate `lukuma-plfa`**:
  - parser, writer canónico y validador de PLF-A 1.0;
  - campos desconocidos preservados para edición externa/AI;
  - tests de roundtrip, orden, solapamientos, raw y tipos.
- **Proyectos** en `~/Documents/Lukuma Projects/<slug>/`:
  - `<slug>.plfa` + `assets/`;
  - crear, listar, abrir, guardar, revelar y borrar;
  - extensión `title:` para el nombre visible;
  - errores de validación en la UI.
- **Media**:
  - importar audio y normalizarlo a 24 kHz mono con `POST /audio/normalize`;
  - añadir desde el historial global copiando el WAV a `assets/`;
  - origen, texto, voz, pasos y guidance en `CLIPS:` para procedencia;
  - audición, contador de usos y borrado con confirmación (solo si no está en
    el timeline).
- **Canales y timeline básico**:
  - arranque con `L1`;
  - añadir/eliminar canales, mute y gain;
  - añadir media al canal activo al final;
  - bloques temporales con duración y riel;
  - autosave PLF-A después de cada cambio.
- Pruebas reales:
  - proyecto “Timeline Test” creado en Documents;
  - dos clips del historial copiados a Media y colocados en L1/L2;
  - audio importado de 10 s normalizado a 24 kHz mono;
  - dos canales y duración recalculada (4.96 s) tras añadir clips.
- Documentación: `docs/adr/0009-projects-plfa.md` y engine README.

Limitaciones:

- La edición interactiva del timeline se entregó en el Slice 9.
- Generar audio dentro del proyecto, mixer/export y zoom se entregaron en el
  Slice 10.
- Los campos de procedencia en `CLIPS:` son una extensión compatible de PLF-A;
  falta reflejarlos formalmente en `plf-spec`.

## Slice 9 — entregado

- **Edición PLF-A**:
  - `update_entry` mueve, recorta y cambia de canal manteniendo `i/o` y
    `raw:CLIP@in-out` sincronizados;
  - `split_entry` divide en el playhead o en el centro conservando procedencia y
    repartiendo fades;
  - `remove_entry` quita clips sin borrar el asset de Media;
  - validación de solapes, límites del clip y fades.
- **Timeline interactivo**:
  - arrastre horizontal con pointer capture y preview en vivo;
  - handles de trim y fades en el clip seleccionado;
  - snapping a rejilla de 0.05 s y a bordes de otros clips/playhead (Alt lo
    desactiva);
  - playhead en regla y canales, clic para posicionar;
  - inspector con canal, in/out, gain, fade in/out, dividir y quitar.
- **Preview mezclado**:
  - comando `preview_project` mezcla en Rust respetando lane gain/mute, clip
    gain, fades y offsets, con resample lineal si hace falta;
  - reproducción WAV en la webview con play/pausa y playhead sincronizado.
- **Pruebas**:
  - 9 tests de PLF-A (incluye mover/trim/split/fades y solapes);
  - tests de mezcla, offsets, fades, mono→stereo y formatos WAV;
  - prueba real de drag, trim, fade, división, borrado, snapping y preview en
    `Timeline Test`, restaurando el proyecto al estado original.
- Documentación: README/PLAN y captura nueva de la timeline.

## Slice 10 — entregado

- **Generación dentro del proyecto**:
  - comando `generate_project_audio` con `SynthRequest` + `SynthMeta`;
  - `engine::synthesize` se llama con `meta = None`, así que el audio **no entra
    en el historial global**;
  - el WAV se guarda en `assets/CLPxxx.wav` y se añade a `CLIPS:` con
    `origin:generated`, voz, texto, idioma, modo, pasos y guidance;
  - la voz se deduplica por `vid` dentro del proyecto;
  - modal de generación en Media con voz, idioma, pasos, guidance y texto.
- **Export WAV**:
  - `export_project_mix` reutiliza el mixer del preview (lane gain/mute, clip
    gain, fades, offsets) y escribe en Descargas con el nombre del proyecto.
- **Zoom**:
  - control 1.0×–4.0× que ensancha el canvas del timeline y usa scroll
    horizontal; los clips, el playhead y el drag siguen funcionando.
- **Pruebas reales**:
  - generación de 4.8 s con Ana diseñada en `Timeline Test`;
  - historial global intacto (11 entradas antes y después);
  - export `~/Downloads/Timeline Test.wav` de 238 KB;
  - zoom 1.5× con scroll y controles sin texto residual.
- **Limitaciones**: no hay regeneración por clip, waveforms, persistencia del
  zoom ni export con diálogo nativo; el preview sigue cargando el mix completo en
  memoria.

## Slice 11 — entregado

- **Calibración RTF**:
  - `engine::synthesize` mide el tiempo de pared y la duración del audio en cada
    síntesis exitosa;
  - `eta::apply_sample` calcula `(elapsed - overhead) / audio` y actualiza el
    RTF con una media exponencial 75/25;
  - `calibration.json` persiste RTF, overhead, número de muestras y fecha;
  - comando `calibrate_eta` sintetiza una frase fija y descarta el audio para
    calibrar sin ensuciar el historial.
- **ETA**:
  - `Calibration::estimate_seconds` estima voz→texto con 14 caracteres/s, factor
    de pasos `steps/32`, RTF medido y overhead de 0.8 s por petición;
  - ETA total y por segmento en la UI; se recalibra automáticamente tras cada
    segmento;
  - botón **Calibrar ETA** en el editor y en Ajustes → Motor, con RTF y número de
    medidas visibles.
- **Progreso**:
  - barra superior con segmento actual, porcentaje y segundos restantes;
  - el tiempo restante se ajusta con el ritmo real (`elapsed / completado`) y la
    barra inferior muestra los segundos restantes mientras genera.
- **Pruebas reales**:
  - calibración inicial RTF ~0.53× con 1 medida;
  - generación de 3 segmentos (222 caracteres) con ETA ~10.8 s y RTF final
    ~0.54× tras 7 medidas;
  - historial de prueba limpiado y calibración real conservada.
- **Tests**: 6 de `lukuma-core` y 14 de escritorio (incluye media exponencial y
  muestras inválidas).
- **Limitaciones**: 14 caracteres/s es una heurística común ES/EN; el slider de
  velocidad aún no llega al motor; no se modela el tiempo de carga del modelo ni
  la variación por voz.

## Slice 12 — entregado

- **Backend `monitor`**:
  - `sysinfo` para CPU global y RAM usada/total;
  - GPU desde `ioreg -r -d 1 -c AGXAccelerator` (`Device Utilization %` y memoria
    en uso), con fallback a `IOAccelerator`;
  - presión térmica nativa con `NSProcessInfo::thermalState` (Nominal/Fair/
    Serious/Critical);
  - caché de GPU de 2 s para no lanzar `ioreg` en cada poll.
- **UI**:
  - barra superior con CPU/GPU/RAM reales y tooltip con RAM y térmica;
  - Ajustes → Motor con CPU, GPU, RAM, térmica, ETA y backend;
  - poll de estado + métricas cada 1.2 s.
- **Pruebas reales**:
  - CPU 9% / GPU 0% / RAM 69% en reposo;
  - durante una síntesis: CPU 19–23%, GPU 55–87%, RAM 78–82%, térmica Nominal;
  - tests de parseo de IOReg y de muestreo sin pánico.
- **Tests**: 16 de escritorio y 6 de core.
- **Limitaciones**:
  - la temperatura SMC real requiere privilegios/`powermetrics`; se muestra
    presión térmica en su lugar;
  - no hay desglose por proceso, historial de métricas ni alertas;
  - la GPU se lee vía IOReg (macOS); en otras plataformas queda `—`.

## Slice 13 — entregado

- **Preferencias** (`Preferences`):
  - `export_dir` persistente y validada (cae en Descargas si no existe);
  - `theme` `dark`/`light` persistente; el tema se aplica al instante;
  - comando `update_preferences` y `pick_folder` con `osascript choose folder`.
- **Audio**:
  - `audio::export_wav` recibe la carpeta destino;
  - exportaciones de voz y de proyecto usan la carpeta configurada.
- **Packs locales**:
  - importar una carpeta con los archivos oficiales de OmniVoice o Qwen ASR;
  - validación de archivos requeridos, copia recursiva a Application Support,
    activación en settings y reinicio del motor;
  - se rechaza sobrescribir un pack gestionado sin quitarlo antes.
- **Logs**:
  - abrir la carpeta de logs de la app desde Ajustes.
- **Apariencia**:
  - tema claro beta con overrides de superficies, textos, inputs, timeline y
    modales;
  - captura de la app y de Ajustes en claro.
- **Tests**: 17 de escritorio (incluye copia recursiva de packs); `fmt` y
  `clippy` limpios.
- **Limitaciones**:
  - no hay catálogo remoto de packs ni firma de packs; el usuario debe aportar
    una carpeta con el layout exacto;
  - el tema claro es beta y algunos controles nativos conservan su estilo;
  - la UI sigue en español; la traducción EN completa queda para más adelante;
  - el formato de exportación sigue siendo WAV 24 kHz mono.

## Slice 14 — entregado

- **Bundle macOS**:
  - `minimumSystemVersion` 13.5, `hardenedRuntime` y `entitlements.plist` con
    audio-input + allow-jit;
  - DMG 660×400 con fondo `src-tauri/dmg/background.png`, app a la izquierda y
    Aplicaciones a la derecha.
- **Release**:
  - `scripts/release_macos.sh` compila `.app` + `.dmg`, verifica firma y
    opcionalmente notariza/staplea app y DMG con `notarytool`;
  - `docs/RELEASE.md` con variables, credenciales, QA y limitaciones.
- **Engine pack**:
  - `engine/VERSION` y copia desde el instalador de desarrollo;
  - `import_engine_pack` valida `bin/python` + `server.py`, copia con rollback,
    detiene/reinicia el motor y se expone en Ajustes → Motor;
  - modelos/ASR siguen actualizándose desde packs locales (Slice 13).
- **Verificado**:
  - build release real: `.app` 13 MB, DMG 5.1 MB;
  - DMG contiene `.background/background.png` y el layout de 660×400;
  - app release lanza y arranca el engine desde Application Support;
  - engine pack muestra versión 0.1.0-alpha.1.
- **Tests**: 18 de escritorio, 9 PLF-A y 6 core.
- **Limitaciones**:
  - el build local sin `APPLE_SIGNING_IDENTITY` es ad-hoc y Gatekeeper lo
    rechaza; hace falta certificado Developer ID y notarización;
  - el engine pack no se embebe ni se firma por separado;
  - no hay updater remoto automático de la app; se distribuye DMG nuevo;
  - queda pendiente QA en un Mac limpio con datos de usuario vacíos.

## Alpha 0.1.0-alpha.1 — en curso

- Versión alpha en los cuatro crates, `tauri.conf.json` y `engine/VERSION`.
- Footer de la app usa `CARGO_PKG_VERSION`, así que muestra la versión real.
- **Logo lúcuma provisional**:
  - SVG en `src-tauri/icons/icon.svg` y `docs/assets/logo-lucuma.svg`;
  - fruta dorada sobre piel verde-marrón, hoja verde y micro con la pepa como
    cápsula interior;
  - iconos PNG/ICNS/ICO regenerados desde el SVG.
- DMG actualizado a la paleta lúcuma (verde oliva, dorado y marrón).
- Nombre de artefacto: `Lukuma Voice Creator_0.1.0-alpha.1_aarch64.dmg`.
- Próximo paso: QA en Mac limpio, firma/notarización con Developer ID y
  publicación de la alpha.
