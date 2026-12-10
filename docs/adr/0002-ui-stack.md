# ADR-002 — Stack de interfaz

- **Estado:** aceptado
- **Fecha:** 2026-12-09
- **Decisores:** Rafael Olivares

## Contexto

La app debe ser ligera, moderna y exclusiva de macOS Apple Silicon. El usuario
pidió expresamente Rust y una estética minimalista, con sliders precisos y una
UI más cuidada que el prototipo Gradio.

## Opciones consideradas

| Opción | Pros | Contras |
|---|---|---|
| **Tauri 2 + Leptos 0.8** | Todo el código es Rust; binario pequeño; WebView del sistema; buen ecosistema WASM | El DOM es web; algunas utilidades requieren JS mínimo |
| Tauri + Svelte/React | Máxima madurez y librerías UI | UI en JS/TS, no “todo Rust” |
| Dioxus | UI Rust, familiar a React | 0.8 en alpha; ecosistema joven |
| Slint | UI nativa Rust, estable | Menos flexible para un diseño custom |
| SwiftUI | Máxima integración macOS | No es Rust; habría dos lenguajes |

## Decisión

- **Tauri 2** para el shell nativo, IPC y empaquetado.
- **Leptos 0.8 CSR** con **Trunk** para la UI, sin Node/npm.
- **Tailwind CSS 4 standalone** con tokens tipo shadcn (colores, radios,
  superficies). La estética se implementa con componentes propios reutilizables.
- `leptos-shadcn-ui` queda como fuente opcional de componentes; no se usa el
  meta-crate en el Slice 1 para evitar dependencias frágiles. Se incorporará por
  componente (botón, input, diálogo) cuando aporte valor real.
- Iconos SVG inline (estilo Lucide) para mantener el bundle pequeño.
- El estado del motor llega por `invoke` de Tauri; en el navegador hay un
  fallback mock para desarrollar la UI sin la app.

## Consecuencias

- El binario de UI es WASM; el bundle final se mide en el Slice 11.
- La UI corre en WKWebView (Safari), lo que garantiza buen rendimiento y
  compatibilidad con el sistema.
- El diseño depende de Tailwind y de los tokens; no hay runtime JS de UI.
- El comando `engine_status` de Tauri es el primer contrato del motor; el
  sidecar real se conectará en el Slice 3.
