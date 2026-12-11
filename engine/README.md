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
- `POST /audio/normalize` con JSON:
  ```json
  {
    "audio_b64": "…",
    "filename": "music.wav"
  }
  ```
  Decodifica y convierte a mono 24 kHz **sin recortar**, para importar audio a
  proyectos. Devuelve `audio_b64` (WAV), `sample_rate`, `duration` y
  `filename`.

## Desarrollo

El runtime MLX vive en el directorio de datos de la app:

```bash
~/Library/Application Support/com.lukuma.voicecreator/engine
```

Para instalar el engine pack de desarrollo desde un venv existente:

```bash
./scripts/install_engine_dev.sh /tmp/mlx-omni
```

El instalador copia el venv, `engine/server.py` y `engine/VERSION` al
directorio de datos. En distribución, el engine pack se entrega como carpeta
aparte y se actualiza desde **Ajustes → Motor → Instalar/actualizar engine pack…**; este
script es la ruta de desarrollo.

El modelo ASR es opcional y se pasa explícitamente:

```bash
python engine/server.py --model <tts> --port 49834 --asr <ruta-asr>
```

Si no se pasa `--asr`, el sidecar no descarga nada y pide escribir la
transcripción de referencia. La app lo gestiona desde Ajustes → Transcripción
(instalar, usar caché o quitar).
