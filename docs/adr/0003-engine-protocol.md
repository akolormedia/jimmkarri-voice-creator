# ADR-003 — Protocolo del motor MLX

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

La app necesita un motor de inferencia MLX que viva fuera del proceso Tauri para
no bloquear la UI, poder reiniciarse y registrar logs. El motor usa Python/MLX;
el core y la UI son Rust.

## Decisión

- Sidecar `engine/server.py` lanzado por Tauri.
- Escucha solo en `127.0.0.1` en un puerto efímero asignado por el core.
- Protocolo JSON:
  - `GET /health` → estado, backend, modelo.
  - `POST /generate` → `text`, `language`, `num_steps`, `guidance_scale`,
    `instruct`, `ref_audio`, `ref_text`; devuelve WAV en base64, sample rate,
    duración y pasos.
  - `POST /voice/prepare` → audio base64/filename; decodifica, normaliza a mono
    24 kHz, recorta a 10 s y transcribe con Qwen3-ASR si no hay `ref_text`.
- El core:
  - inicia el sidecar al completar el onboarding o al arrancar con onboarding
    ya completado;
  - consulta el estado por TCP (puerto abierto = modelo cargado);
  - guarda stdout/stderr en `logs/engine.log`;
  - expone `engine_status`, `engine_logs`, `start_engine`, `restart_engine` y
    `synthesize`;
  - detiene el proceso al salir.
- El sidecar tiene un **watchdog de proceso padre**: si la app desaparece, se
  cierra solo.

## Consecuencias

- El motor se puede swapar (MLX, futuro Rust/Candle) sin tocar la UI.
- El audio viaja en base64 (~33% de overhead) para simplificar el paso de audio
  a la WebView; en un slice futuro se puede servir por archivo/protocolo de
  assets cuando haya historial.
- Las generaciones se serializan con un lock en Python.
- El engine pack (runtime) es un requisito separado; el instalador de producción
  se resolverá en empaquetado. Para desarrollo existe
  `scripts/install_engine_dev.sh`.
