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
