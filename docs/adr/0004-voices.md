# ADR-004 — Voces, referencias y consentimiento

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

La clonación necesita una muestra de voz de referencia y su transcripción. El
usuario puede grabar o importar audio, y debe confirmar que tiene permiso para
clonar esa voz. Los datos son locales y deben sobrevivir reinicios de la app.

## Decisión

- Cada voz vive en
  `~/Library/Application Support/com.jimmkarri.voicecreator/voices/<id>/ref.wav`
  y se indexa en `voices/voices.json`.
- El sidecar (`POST /voice/prepare`) decodifica el audio, lo convierte a mono
  24 kHz, lo recorta a los primeros 10 s y, si no hay texto de referencia, lo
  transcribe con **Qwen3-ASR 0.6B (8-bit)**.
- El alta exige `consent: true`; el backend rechaza cualquier alta sin
  consentimiento y el perfil guarda ese dato.
- El perfil (`VoiceProfile`) incluye `id`, nombre, idioma, transcripción, ruta
  del WAV, duración, consentimiento y fecha.
- La síntesis con clonación pasa la ruta absoluta del WAV y la transcripción al
  motor MLX (`ref_audio`, `ref_text`).
- Borrar una voz elimina su carpeta y su entrada del índice. La UI pide
  confirmación dentro de la app (no `window.confirm`, que no es fiable en
  WKWebView).

## Consecuencias

- La app puede clonar completamente offline una vez descargados los pesos TTS
  (y, para transcripción automática, el ASR).
- El índice es JSON legible y la carpeta es estable; una migración a SQLite
  puede llegar con proyectos/historial.
- El audio de referencia se guarda sin cifrar en el directorio de la app.
- El límite de subida es ~35 MB (base64); la muestra se recorta a 10 s, por lo
  que el límite no afecta al uso normal.
- El modelo ASR se descarga la primera vez que se transcribe; integrarlo en el
  model manager/onboarding queda pendiente.
