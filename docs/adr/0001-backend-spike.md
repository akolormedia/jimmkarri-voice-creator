# ADR-001 — Motor de inferencia

- **Estado:** propuesto (spike en curso)
- **Fecha:** 2026-12-09
- **Decisores:** Rafael Olivares

## Contexto

La app debe ser local, ligera y exclusiva de macOS Apple Silicon en v1. OmniVoice
es un modelo PyTorch; existen alternativas comunitarias en Rust/Candle y MLX.

La licencia de los pesos es **CC-BY-NC**; la app es open source y no comercial.

## Candidatos

1. **`omnivoice-rs`** — Rust/Candle, backend Metal, servidor OpenAI-compatible,
   ASR GGUF. Todo el runtime sería Rust.
2. **MLX-Audio** — `mlx-community/OmniVoice-bf16` (1.64 GB), Python/MLX,
   optimizado para Apple Silicon.
3. **PyTorch/MPS** — referencia actual; entorno ~1 GB y RTF ~2.8.

## Criterios

- Inteligibilidad y fidelidad de clonación (verificación ASR + escucha).
- RTF a 32 pasos: aceptable ≤ 1.0; objetivo ≤ 0.5.
- RAM máxima y tiempo de carga.
- Tamaño del binario/entorno y facilidad de empaquetado/notarización.
- Voz clonada, diseño, idioma, long-form y regeneración.
- Riesgo de mantenimiento.

## Resultado del spike

Pendiente. Completar con:

| Métrica | omnivoice-rs | MLX-Audio | PyTorch/MPS |
|---|---|---|---|
| RTF (32 pasos) | | | |
| RTF (16 pasos) | | | |
| RAM máx. | | | |
| Carga en frío | | | |
| Tamaño runtime | | | |
| Calidad (ASR) | | | |

## Decisión

Pendiente.

## Consecuencias

Pendiente.
