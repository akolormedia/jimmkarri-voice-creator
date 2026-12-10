# MLX engine sidecar

`server.py` es el sidecar de síntesis. Carga `mlx-community/OmniVoice-bf16` una
vez y expone:

- `GET /health`
- `POST /generate` con JSON:
  ```json
  {
    "text": "Hola",
    "language": "es",
    "num_steps": 32,
    "guidance_scale": 2.0,
    "instruct": "",
    "ref_audio": null,
    "ref_text": null
  }
  ```
  Devuelve `audio_b64` (WAV), `sample_rate`, `duration`.
- `POST /voice/prepare` con JSON:
  ```json
  {
    "audio_b64": "…",
    "filename": "ref.wav",
    "language": "es",
    "ref_text": ""
  }
  ```
  Decodifica cualquier formato soportado por `mlx_audio.audio_io`, convierte a
  mono 24 kHz, recorta a 10 s y transcribe con Qwen3-ASR si `ref_text` está
  vacío. Devuelve `audio_b64` (WAV), `sample_rate`, `duration` y `transcript`.

## Desarrollo

El runtime MLX vive en el directorio de datos de la app:

```bash
~/Library/Application Support/com.jimmkarri.voicecreator/engine
```

Para instalar el engine pack de desarrollo desde un venv existente:

```bash
./scripts/install_engine_dev.sh /tmp/mlx-omni
```

El instalador copia el venv y `engine/server.py` al directorio de datos. El
runtime MLX se descargará desde el onboarding en un slice de empaquetado; este
script es solo para desarrollo/pruebas.
