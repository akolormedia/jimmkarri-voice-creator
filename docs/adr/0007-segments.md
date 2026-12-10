# ADR-007 — Segmentación real y unión de audio

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

Hasta el Slice 5 el editor mostraba una previsualización de segmentos, pero
enviaba todo el texto al motor en una sola generación. Para textos largos hacía
falta generar por partes, poder regenerar una parte concreta, reordenar, unir y
exportar el resultado.

## Decisión

- **Segmentación** en la UI:
  - los saltos de línea son cortes explícitos;
  - finales de frase (`.`, `!`, `?`) cortan a partir de ~55 caracteres;
  - los párrafos muy largos se cortan por palabra a ~140 caracteres.
- **Generación secuencial** desde la UI: cada segmento se envía a
  `POST /generate` con `meta = null`, por lo que no se guarda en el historial.
  La UI actualiza estado, duración y audio de cada tarjeta.
- **Unión en Rust** (`src-tauri/src/audio.rs`):
  - decodifica cada WAV base64 con `hound`;
  - valida misma frecuencia y canales;
  - convierte a PCM 16-bit y escribe un WAV único;
  - calcula la duración total y guarda **una sola entrada de historial** con el
    texto completo y la voz usada.
- **Regenerar** un segmento vuelve a llamar al motor solo con ese texto y las
  opciones actuales. La UI marca el resultado unido como obsoleto y cambia el
  botón principal a **Unir y guardar**.
- **Reordenar** intercambia los segmentos y actualiza el texto del editor con
  un flag interno para que el efecto de sincronización no borre los audios.
- **Invalidez**: editar el texto, borrar la voz o cambiar voz/idioma limpia el
  audio generado; cambiar pasos/guidance no limpia, pero la unión usa los valores
  actuales para los metadatos.
- **Exportar** escribe el WAV en `~/Downloads` con nombre seguro y sufijo si ya
  existe. El diálogo nativo “Guardar como” queda para el empaquetado.

## Consecuencias

- El motor sigue serializando las generaciones; la UI muestra progreso por
  segmento en lugar de una sola espera opaca.
- Los WAV de cada segmento viven en memoria (base64) mientras dure la sesión;
  el historial solo conserva el WAV final, como exige el producto.
- Los segmentos no se persisten por separado; una futura edición manual o
  drag-and-drop necesitará un modelo de documento.
- La unión actual asume la salida del mismo modelo (24 kHz mono); frecuencias
  distintas devuelven un error claro.
- El ETA sigue siendo heurístico hasta el Slice 8.
