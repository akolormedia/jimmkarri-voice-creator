# ADR-012 — Preferencias, packs locales y tema claro

- **Estado:** aceptado
- **Fecha:** 2026-12-10
- **Decisores:** Rafael Olivares

## Contexto

Ajustes ya cubría modelos, ASR, términos, motor y legal, pero faltaban
preferencias de producto: carpeta de exportación, apariencia, acceso a logs y una
forma de usar packs locales sin depender de la red. El plan original mencionaba
packs de modelos y tema claro opcional.

## Decisión

- **Preferencias** en `settings.json`:
  - `export_dir: Option<String>`; si falta o la carpeta desaparece, se usa
    Descargas;
  - `theme: "dark" | "light"`, aplicado con `data-theme` en `<html>`.
- **Selector de carpetas** con `osascript choose folder` desde Rust. Evita añadir
  el plugin de diálogos y mantiene la app macOS-only.
- **Packs locales**: el usuario elige una carpeta con el layout oficial de
  OmniVoice o Qwen3-ASR. El backend:
  1. valida los archivos requeridos;
  2. copia recursivamente a `Application Support/.../models/<dir>`;
  3. actualiza `model_path`/`asr_path`;
  4. reinicia el motor.
  No se sobrescribe un pack gestionado existente; hay que quitarlo antes.
- **Exportaciones** usan `export_dir` mediante `settings::export_target`.
- **Tema claro** como conjunto de overrides CSS `[data-theme="light"]` sobre los
  tokens y componentes principales; se marca como beta.
- **Logs**: botón que abre `app_log_dir` en Finder.

## Consecuencias

- La app no necesita red para instalar un pack ya descargado.
- El layout de pack es estricto; un pack incompleto falla con la lista de
  archivos que faltan. No hay firma/checksum de packs en este slice.
- Importar un pack de 1–2 GB copia los datos; se hace en `spawn_blocking` para no
  bloquear la UI.
- El tema claro es una capa de overrides, no una refactorización completa a
  variables; algunos controles nativos (audio, scrollbars) mantienen el estilo
  del sistema.
- La UI permanece en español; la internacionalización completa no entra aquí.

## Alternativas descartadas

- **Plugin de diálogos de Tauri:** más dependencias y permisos para una sola
  función; `osascript` es suficiente en macOS.
- **Descargar packs desde un catálogo remoto:** requiere backend/CDN, firmas y
  gestión de versiones; fuera de alcance.
- **Tema claro reescribiendo todos los colores:** demasiado riesgo para un
  slice; los overrides permiten iterar y volver atrás.
