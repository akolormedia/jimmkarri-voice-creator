# ADR-006 — Gestión del modelo ASR

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

La transcripción automática de referencias usa Qwen3-ASR 0.6B (8-bit,
Apache-2.0, ~1 GB). Descargarlo silenciosamente en la primera transcripción
rompe la promesa de “offline tras las descargas” y no da control al usuario.

## Decisión

- El ASR se trata como un modelo opcional independiente del TTS:
  - constantes propias (`ASR_ID`, `ASR_REPO`, `ASR_FILES`, `ASR_LICENSE`);
  - estado en `AppState.models` junto al modelo de voz;
  - ruta persistida en `settings.json` como `asr_path`.
- Ajustes muestra estado, ruta y acciones:
  - **Instalar ASR (~1 GB)**: descarga reanudable con Range, tamaños exactos y
    SHA-256 al directorio gestionado de la app;
  - **Usar ASR en caché**: detecta un snapshot completo en HuggingFace;
  - **Quitar ASR**: borra solo la copia gestionada; el caché de HF no se toca.
- El engine manager pasa `--asr <ruta>` al sidecar si hay una ruta válida en
  ajustes o un snapshot completo en el caché. Al instalar/quitar ASR se
  reinicia el sidecar.
- El sidecar no descarga nada por su cuenta:
  - si recibe `--asr`, carga esa ruta;
  - si no, y se pide transcribir sin `ref_text`, devuelve un error claro y la UI
    sugiere escribir la transcripción o instalar el modelo.
- El onboarding sigue descargando solo el TTS; el ASR se instala desde Ajustes.

## Consecuencias

- Con ASR instalado o en caché, la transcripción de voces es totalmente
  offline.
- Sin ASR, la creación de voces sigue funcionando si el usuario escribe la
  transcripción de referencia.
- El modelo ocupa ~1 GB adicional en la copia gestionada.
- El instalador del engine pack y el ASR se integrarán en el empaquetado final.
