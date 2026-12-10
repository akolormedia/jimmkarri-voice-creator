#!/usr/bin/env python3
"""Escalado de pasos de MLX-Audio para presets y ETA."""

import time
from pathlib import Path

import mlx.core as mx
import numpy as np
from mlx_audio.audio_io import write as audio_write
from mlx_audio.tts.models.omnivoice.utils import create_voice_clone_prompt
from mlx_audio.tts.utils import load_model

ART = Path(__file__).resolve().parent.parent / "artifacts"
REF_TEXT = (
    "Hola, me llamo Paulina. Estoy grabando una muestra de mi voz para probar "
    "la clonación con inteligencia artificial."
)
TEXT = "Hola, esta es una prueba de clonación de voz con Jimmkarri Voice Creator."

model = load_model("mlx-community/OmniVoice-bf16")
tokens = create_voice_clone_prompt(str(ART / "ref8.wav"), tokenizer=model.audio_tokenizer)
mx.eval(tokens)

for steps in (16, 32, 48):
    t0 = time.time()
    result = list(
        model.generate(
            text=TEXT,
            language="spanish",
            ref_tokens=tokens,
            ref_text=REF_TEXT,
            num_steps=steps,
            guidance_scale=2.0,
        )
    )[0]
    elapsed = time.time() - t0
    audio = np.array(result.audio)
    duration = len(audio) / result.sample_rate
    audio_write(str(ART / f"mlx_{steps}steps.wav"), audio, result.sample_rate)
    print(
        f"steps={steps} gen_s={elapsed:.2f} audio_s={duration:.2f} "
        f"rtf={elapsed / duration:.3f}",
        flush=True,
    )
