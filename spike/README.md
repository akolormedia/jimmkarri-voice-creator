# Spike 0 — comparativa de motores

Este directorio es temporal y no forma parte del producto.

Objetivo: decidir el motor de inferencia con datos medidos en el Mac de desarrollo
(Apple M4, 17 GB RAM).

## Candidatos

- `omnivoice-rs`: https://github.com/FerrisMind/omnivoice-rs
- MLX-Audio: https://github.com/Blaizzy/mlx-audio
- PyTorch/MPS: referencia actual

## Cómo reproducir

```bash
# Requisitos
rustc --version
python3 --version
ffmpeg -version

# Referencia de 10 s en español (se genera con `say` y se recorta)
./scripts/make_ref.sh
```

Los resultados se anotan en `docs/adr/0001-backend-spike.md`.

## Artefactos

- `artifacts/` (ignorado por git): audios de prueba, logs y medidas.
- `scripts/`: utilidades de medición.

## Criterios

- RTF ≤ 1.0 a 32 pasos (objetivo ≤ 0.5).
- Audio inteligible (verificación con Whisper).
- Voz clonada, diseño, idioma y long-form.
- RAM y tamaño de runtime razonables para una app ligera.
