# Avisos de terceros

## OmniVoice

- Código: Apache-2.0 — https://github.com/k2-fsa/OmniVoice
- Pesos preentrenados: **CC-BY-NC** — uso **no comercial**. El modelo no se
  distribuye con esta aplicación: se descarga aparte y el usuario acepta los
  términos antes de usarlo.

## MLX-Audio (motor elegido)

- MIT — https://github.com/Blaizzy/mlx-audio
- Modelo: `mlx-community/OmniVoice-bf16` (pesos CC-BY-NC, ver arriba).
- Se ejecuta como sidecar local; no se incluye en el repositorio.

## omnivoice-rs (evaluado, no usado en v1)

- Apache-2.0 — https://github.com/FerrisMind/omnivoice-rs
- Se evaluó en el Spike 0; su backend Metal no alcanzó el objetivo de RTF.

## Tauri

- MIT / Apache-2.0 — https://tauri.app

## Leptos

- MIT — https://leptos.dev

## Tailwind CSS

- MIT — https://tailwindcss.com

## Rust crates

Las dependencias individuales conservan sus licencias. Se revisarán con
`cargo deny` en un slice posterior. Los datos completos estarán en
`deny.toml` / `THIRD_PARTY_LICENSES.html` cuando se active el pipeline de
licencias.
