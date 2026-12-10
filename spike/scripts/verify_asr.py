#!/usr/bin/env python3
"""Transcribe los audios del spike y compara con el texto esperado."""

import difflib
import re
import sys
from pathlib import Path

from transformers import pipeline

HERE = Path(__file__).resolve().parent
ART = HERE.parent / "artifacts"
EXPECTED = "Hola, esta es una prueba de clonación de voz con Jimmkarri Voice Creator."

FILES = [
    ART / "pytorch_baseline.wav",
    ART / "mlx_baseline.wav",
    ART / "rust_baseline.wav",
]


def normalize(text: str) -> str:
    text = text.lower()
    text = re.sub(r"[^\wáéíóúüñ]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


pipe = pipeline(
    "automatic-speech-recognition",
    model="openai/whisper-small",
    dtype="float32",
    device="mps",
)

for path in FILES:
    if not path.is_file():
        print(f"{path.name}: falta")
        continue
    text = pipe(str(path))["text"].strip()
    ratio = difflib.SequenceMatcher(
        None, normalize(EXPECTED), normalize(text)
    ).ratio()
    print(f"{path.name}: {ratio:.3f} | {text}")
