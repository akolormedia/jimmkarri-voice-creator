#!/usr/bin/env python3
"""Baseline MLX-Audio para el spike (Apple Silicon)."""

import resource
import time
from pathlib import Path

import mlx.core as mx
import numpy as np
from mlx_audio.audio_io import write as audio_write
from mlx_audio.tts.models.omnivoice.utils import create_voice_clone_prompt
from mlx_audio.tts.utils import load_model

HERE = Path(__file__).resolve().parent
ART = HERE.parent / "artifacts"
REF = ART / "ref8.wav"
OUT = ART / "mlx_baseline.wav"
REF_TEXT = (
    "Hola, me llamo Paulina. Estoy grabando una muestra de mi voz para probar "
    "la clonación con inteligencia artificial."
)
TEXT = "Hola, esta es una prueba de clonación de voz con Jimmkarri Voice Creator."
STEPS = 32
MODEL = "mlx-community/OmniVoice-bf16"

t0 = time.time()
model = load_model(MODEL)
load_s = time.time() - t0

t0 = time.time()
ref_tokens = create_voice_clone_prompt(str(REF), tokenizer=model.audio_tokenizer)
mx.eval(ref_tokens)
prompt_s = time.time() - t0

times = []
audio = None
rate = None
for i in range(2):
    t0 = time.time()
    results = list(
        model.generate(
            text=TEXT,
            language="spanish",
            ref_tokens=ref_tokens,
            ref_text=REF_TEXT,
            num_steps=STEPS,
            guidance_scale=2.0,
        )
    )
    times.append(time.time() - t0)
    audio = np.array(results[0].audio)
    rate = results[0].sample_rate

duration = len(audio) / rate
audio_write(str(OUT), audio, rate)
maxrss_mb = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1e6

print(f"device=mlx dtype=bf16 steps={STEPS}")
print(f"load_s={load_s:.2f} prompt_s={prompt_s:.2f}")
print(f"gen1_s={times[0]:.2f} gen2_s={times[1]:.2f} audio_s={duration:.2f}")
print(f"rtf_run1={times[0] / duration:.3f} rtf_run2={times[1] / duration:.3f}")
print(f"maxrss_mb={maxrss_mb:.0f}")
print(f"output={OUT}")
