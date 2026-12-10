# Spike 0 — resultados

Entorno: Apple M4, 17 GB RAM, macOS 26.7, Xcode 26.5, Rust 1.95.
Referencia: `spike/artifacts/ref8.wav` (7.3 s, español).
Texto: “Hola, esta es una prueba de clonación de voz con Jimmkarri Voice Creator.”
32 pasos, 2 generaciones (la segunda en caliente).

## Tabla

| Métrica | PyTorch/MPS | MLX-Audio | omnivoice-rs (Metal) |
|---|---|---|---|
| RTF run 1 | 2.463 | 1.107 | 5.989 |
| RTF run 2 | 2.372 | 0.974 | 6.151 |
| Carga del modelo | 3.11 s | 21.05 s (fría) | 0.42 s pipeline; ~30 s primera generación |
| Prompt de referencia | 2.28 s | 1.73 s | incluido en warmup |
| RAM máx. (RSS) | 3149 MB | 1980 MB | 5063 MB |
| Entorno | ~1.0 GB (+3.0 GB modelo) | 494 MB (+1.5 GB modelo) | 15 MB binario (+3.0 GB modelo) |
| Audio generado | 4.76 s | 5.08 s | 4.57 s |
| Similitud ASR | 0.951 | 0.951–0.966 | 0.951 |

## Escalado de pasos (MLX)

| Pasos | RTF | Calidad ASR |
|---|---|---|
| 16 | 0.489 | 0.951 |
| 32 | 0.975 | 0.951 |
| 48 | 1.462 | 0.951 |

Los presets Rápido (16), Normal (32) y Alta (48) tienen sentido: 16 pasos es
la mitad de tiempo y la calidad medida por ASR no cambia en esta prueba.

## Verificación ASR (Whisper small)

- PyTorch: “Hola, esta es una prueba de clonación de voz con Jim Carrey Voice Creator.”
- MLX: “Hola, esta es una prueba de clonación de voz con Jim Carrey/McCarrie Voice Creator.”
- Rust: “Hola, esta es una prueba de clonación de voz con Jim Carrey Voice Creator.”

Todos son inteligibles; el nombre propio se transcribe fonéticamente. La
similitud se calcula sobre texto normalizado con `difflib`.

## Reproducción

```bash
# PyTorch
OmniVoice/.venv/bin/python spike/scripts/pytorch_baseline.py

# MLX (entorno /tmp/mlx-omni)
/tmp/mlx-omni/bin/python spike/scripts/mlx_baseline.py

# ASR
OmniVoice/.venv/bin/python spike/scripts/verify_asr.py
```

Los WAV y el JSON de benchmark quedan en `spike/artifacts/` (ignorado por git).
