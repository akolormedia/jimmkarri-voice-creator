# ADR-009 — Proyectos PLF-A, Media y canales

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

PLF-A 1.0 ya está definido en `akolormedia/plf-spec`. La app necesita proyectos
de audio autocontenidos, una ventana Media y un timeline que empiece con un solo
canal y permita añadir más.

## Decisión

- **Formato:** cada proyecto vive en
  `~/Documents/Lukuma Projects/<slug>/<slug>.plfa` + `assets/`.
  - `.plfa` es la fuente de verdad del timeline.
  - `title:` se guarda como campo extra del header para el nombre visible.
  - los assets se referencian con rutas relativas.
- **Crate `lukuma-plfa`**:
  - parser, writer canónico y validador;
  - preserva campos desconocidos;
  - ordena por `i:` al escribir y recalcula `dur:`;
  - tests de roundtrip, referencias, raw, fades y solapamientos.
- **Media**:
  - importar audio usa el sidecar (`POST /audio/normalize`) para decodificar y
    convertir a 24 kHz mono;
  - añadir del historial copia el WAV a `assets/`; el proyecto no depende del
    historial ni de la voz;
  - `CLIPS:` guarda `origin`, `voice`, `name`, `text`, `lang`, `mode`, `steps` y
    `guidance` como extensión compatible de PLF-A;
  - audición bajo demanda por base64;
  - borrar un asset solo si ningún `raw:` lo referencia, con confirmación.
- **Canales**:
  - el proyecto arranca con `L1`;
  - añadir/eliminar canales (nunca el último), mute y gain;
  - los clips nuevos se añaden al final del canal activo;
  - la UI dibuja bloques temporales proporcionales a `i:`/`o:`.
- **Autosave:** cada comando de proyecto escribe `.plfa` de forma atómica
  (`tmp` + rename) y devuelve `ProjectData` con los avisos de validación.
- **Seguridad de rutas:** los proyectos deben estar dentro de
  `Lukuma Projects`; los assets no pueden escapar de su carpeta.
- La generación dentro del proyecto (Slice 10) guardará clips solo en el
  proyecto y aparecerán en Media, no en el historial global/voz.

## Consecuencias

- PLF-A es el formato canónico; no hay sidecar JSON para el timeline.
- La extensión de procedencia en `CLIPS:` debe documentarse en `plf-spec` en una
  revisión posterior; mientras tanto, encaja en la regla de campos desconocidos.
- Los proyectos son autocontenidos y se pueden abrir/editar con texto/AI.
- **Slice 9:** la edición vive en `PlfaProject::update_entry/split_entry/
  remove_entry`, de modo que `i:/o:` y `raw:` se mantienen sincronizados y la UI
  solo representa el cambio. El writer sigue ordenando por `i:`; el orden
  interno del `Vec<Entry>` no es un invariante.
- El preview se mezcla en Rust (`audio::mix_sources`) con lane gain/mute, clip
  gain, fades y offsets. La webview reproduce un WAV base64; no hay streaming ni
  motor de audio nativo todavía.
- Snapping es una decisión de UI (rejilla 0.05 s + bordes); no se persiste en el
  `.plfa`.
- **Slice 10:** la generación dentro del proyecto usa el motor con
  `meta = None`, de modo que el clip nace directamente en `assets/` y nunca pasa
  por el historial global. La voz se copia/deduplica en `VOICES:` por `vid`.
- El export reutiliza el mismo `render_mix` del preview (una sola ruta de mezcla
  para escuchar y exportar) y escribe el WAV en Descargas.
- El zoom es puramente de UI: ensancha el canvas 1×–4× y no cambia tiempos,
  formato ni persistencia.
