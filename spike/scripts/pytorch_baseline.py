#!/usr/bin/env python3
"""Baseline PyTorch/MPS para el spike (no forma parte del producto)."""

import resource
import time
from pathlib import Path

import soundfile as sf
import torch

from omnivoice import OmniVoice, OmniVoiceGenerationConfig

HERE = Path(__file__).resolve().parent
ART = HERE.parent / "artifacts"
REF = ART / "ref8.wav"
OUT = ART / "pytorch_baseline.wav"
REF_TEXT = (
    "Hola, me llamo Paulina. Estoy grabando una muestra de mi voz para probar "
    "la clonación con inteligencia artificial."
)
TEXT = "Hola, esta es una prueba de clonación de voz con Jimmkarri Voice Creator."
STEPS = 32

t0 = time.time()
model = OmniVoice.from_pretrained(
    "k2-fsa/OmniVoice",
    device_map="mps",
    dtype=torch.float16,
    load_asr=False,
)
load_s = time.time() - t0

t0 = time.time()
prompt = model.create_voice_clone_prompt(ref_audio=str(REF), ref_text=REF_TEXT)
prompt_s = time.time() - t0

config = OmniVoiceGenerationConfig(num_step=STEPS)
times = []
for i in range(2):
    t0 = time.time()
    audio = model.generate(text=TEXT, voice_clone_prompt=prompt, generation_config=config)
    times.append(time.time() - t0)

wav = audio[0]
duration = len(wav) / 24000
sf.write(OUT, wav, 24000)
maxrss_mb = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1e6

print(f"device=mps dtype=float16 steps={STEPS}")
print(f"load_s={load_s:.2f} prompt_s={prompt_s:.2f}")
print(f"gen1_s={times[0]:.2f} gen2_s={times[1]:.2f} audio_s={duration:.2f}")
print(f"rtf_run1={times[0] / duration:.3f} rtf_run2={times[1] / duration:.3f}")
print(f"maxrss_mb={maxrss_mb:.0f}")
print(f"output={OUT}")
