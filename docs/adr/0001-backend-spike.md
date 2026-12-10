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

Medido en Apple M4, 17 GB RAM, macOS 26.7, referencia de 7.3 s y texto de prueba.
32 pasos, 2 generaciones (la segunda en caliente).

| Métrica | omnivoice-rs (Metal) | MLX-Audio | PyTorch/MPS |
|---|---|---|---|
| RTF (32 pasos, run 1) | 5.989 | 1.107 | 2.463 |
| RTF (32 pasos, run 2) | 6.151 | 0.974 | 2.372 |
| Carga del modelo | 0.42 s pipeline; ~14.9 s primer warmup | 21.05 s (frío) | 3.11 s |
| Prompt de referencia | incluido en warmup | 1.73 s | 2.28 s |
| RAM máx. (RSS) | 5063 MB | 1980 MB | 3149 MB |
| Tamaño entorno | binario 15 MB + 3.0 GB modelo | 494 MB + 1.5 GB modelo | ~1.0 GB + 3.0 GB modelo |
| Calidad ASR (similitud) | 0.951 | 0.966 | 0.951 |
| Duración generada | 4.57 s | 5.08 s | 4.76 s |

Notas:
- MLX y PyTorch transcriben “Jimmkarri” como “Jim Carrey/McCarrie”; el resto del
  texto es correcto. La similitud se calcula sobre el texto normalizado.
- MLX no incluye ASR; el spike pasó `ref_text` manual. En producto se usará
  `whisper-rs` o el STT de mlx-audio.
- Rust/Metal se midió con auto y con `--dtype f16`; el resultado es estable en
  ~6× tiempo real. El cuello es `stage0_generate` (~26.4 s de 28 s).
- `weight_dtype=F32` incluso con `--dtype f16`; el backend Metal del port está
  verde pero no optimizado. Es la causa probable del RTF.
- La carga de Rust es baja porque los pesos se materializan de forma perezosa;
  la primera generación completa (warmup) tarda ~30 s. La tabla de RTF es lo
  comparable.



## Decisión

**MLX-Audio** como motor de producción.

Motivos:
- RTF ~0.97–1.11, el único dentro del objetivo ≤1.0; Rust/Metal da ~6× tiempo
  real y PyTorch ~2.4×.
- Menor RAM (1.98 GB vs 5.06 GB de Rust y 3.15 GB de PyTorch).
- Modelo más pequeño (1.5 GB vs 3.0 GB) y entorno menor que PyTorch (494 MB).
- Calidad ASR equivalente o mejor (0.966 vs 0.951).
- El port Rust conserva la ventaja de binario pequeño (15 MB), pero su backend
  Metal no está optimizado; no cumple el criterio de velocidad.

La app mantiene Tauri + Leptos + Rust para todo el core/UI. El motor MLX es un
sidecar Python ligero, empaquetado como “engine pack” descargable en el
onboarding (runtime + mlx-audio), separado del DMG.

## Consecuencias

- El onboarding descarga: engine pack MLX (~350–500 MB objetivo) + modelo
  `mlx-community/OmniVoice-bf16` (1.5 GB) + ASR whisper-rs (~200–500 MB).
- El core gestiona el sidecar con `/health`, logs, reinicio y cancelación.
- El ASR vive en Rust (`whisper-rs`); el motor MLX solo sintetiza.
- `omnivoice-rs` queda como motor experimental/futuro, no en v1; se reevalúa
  cuando su Metal mejore.
- El app sigue siendo ligera (Tauri), pero el pack del motor añade ~0.5 GB. Es
  la compensación por 2.4× más velocidad que PyTorch y la mitad de RAM.

