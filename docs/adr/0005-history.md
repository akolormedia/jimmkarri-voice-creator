# ADR-005 — Historial de audios finales

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

La app debe conservar solo los audios finales, con metadatos suficientes para
reproducirlos, revelarlos, borrarlos y reutilizar su texto/voz/parámetros sin
volver a generarlos.

## Decisión

- Cada síntesis exitosa iniciada desde la UI se guarda automáticamente:
  - WAV en `~/Library/Application Support/com.jimmkarri.voicecreator/history/<id>.wav`;
  - entrada en `history/history.json` con `id`, fecha UTC, etiqueta local,
    título (primera línea), texto completo, nombre/id de voz, idioma, duración,
    pasos, guidance y modo (`create`/`design`).
- El guardado ocurre en el backend justo después de recibir el resultado del
  motor, antes de devolverlo a la UI. La UI refresca la lista al terminar.
- Las pruebas de diagnóstico (`Probar motor`) no llevan metadatos y no se
  guardan.
- El historial se lista de más reciente a más antiguo. Las entradas cuyo WAV ya
  no existe se filtran.
- Borrar una entrada elimina el WAV y su índice. “Revelar” abre Finder con
  `open -R`.
- “Reusar” restaura texto, idioma, pasos, guidance y la voz original si sigue
  existiendo; si no, cae a voz automática.

## Consecuencias

- El historial es independiente de las voces: borrar una voz no borra audios.
- El audio viaja una vez como base64 desde el motor y se escribe a disco; no hay
  streaming ni transcodificación en este slice.
- El índice es JSON legible; proyectos/colecciones y SQLite pueden llegar con el
  historial avanzado.
- `voice_id` ya se guarda en cada entrada, por lo que el **historial propio por
  voz** (Slice 7) será una vista filtrada, sin migración de datos.
- Los WAV se guardan a 24 kHz (salida del modelo), sin recorte adicional.
