# ADR-010 — Calibración de ETA y progreso real

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

El ETA inicial era una heurística fija (`caracteres / 14 · pasos / 32 + 0.8 s`)
que no tenía en cuenta el hardware ni la velocidad real de MLX. El usuario veía
una estimación que podía desviarse mucho, sin progreso durante una generación
larga por segmentos.

## Decisión

- **Medir cada síntesis exitosa** en `engine::synthesize`:
  - tiempo de pared desde el POST hasta la respuesta;
  - duración del audio devuelto.
- Modelo simple: `wall ≈ overhead + rtf · audio_estimado`.
  - `overhead` fijo de 0.8 s por petición;
  - `rtf = (elapsed - overhead) / audio`, limitado a `[0.1, 8.0]`;
  - media exponencial 75/25 para suavizar voces y frases distintas.
- Persistir en `calibration.json` dentro de app data:
  `{ rtf, overhead, samples, updated }`.
- Estimar el audio a partir del texto con **14 caracteres/s** (heurística común
  ES/EN) y escalar por `steps / 32`.
- **Calibrar bajo demanda** con `calibrate_eta`: sintetiza una frase fija de
  ~90 caracteres, descarta el audio y deja que el registro automático actualice
  el modelo. El comando está disponible en el editor y en Ajustes → Motor.
- **Progreso por segmentos**:
  - se estima cada segmento antes de empezar y se suma el total;
  - la barra muestra segmento actual, porcentaje y segundos restantes;
  - el ritmo real (`elapsed / completado`) ajusta el tiempo restante;
  - tras cada segmento se refresca la calibración desde el backend.

## Consecuencias

- El ETA mejora con el uso normal sin pedir al usuario que calibre.
- La calibración es local, sin telemetría, y sobrevive reinicios.
- El modelo no distingue idioma, voz, longitud de frase ni carga del sistema; es
  una aproximación deliberadamente simple.
- El slider de velocidad todavía no se envía al motor, así que no entra en el
  modelo.
- El tiempo de arranque/carga del modelo queda fuera de la medición porque se
  excluye `ensure_ready`.

## Alternativas descartadas

- **Regresión por caracteres/pasos/voz:** requería muchos más datos y UI de
  entrenamiento para v1.
- **Calibrar solo manualmente:** el usuario rara vez lo haría y el ETA quedaría
  obsoleto entre máquinas.
- **Medir en la webview:** no cubre la generación dentro de proyectos, que pasa
  por el backend.
