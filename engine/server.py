#!/usr/bin/env python3
"""Servidor local de síntesis OmniVoice (MLX) para Jimmkarri Voice Creator.

Se ejecuta como sidecar y solo escucha en 127.0.0.1. Carga el modelo una vez y
mantiene un lock para serializar las generaciones.
"""

import argparse
import base64
import io
import json
import os
import threading
import time
import traceback
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import numpy as np
from mlx_audio.audio_io import write as audio_write

LANGUAGE_MAP = {
    "auto": "None",
    "es": "spanish",
    "en": "english",
    "pt": "portuguese",
    "fr": "french",
    "de": "german",
    "zh": "chinese",
    "ja": "japanese",
    "ko": "korean",
    "it": "italian",
    "ru": "russian",
}

MODEL = None
MODEL_LOCK = threading.Lock()
MODEL_PATH = None


def log(message: str) -> None:
    print(message, flush=True)


def watch_parent() -> None:
    """Sale si la app que lanzó el sidecar desaparece (evita procesos huérfanos)."""
    parent = os.getppid()
    while True:
        time.sleep(1)
        if os.getppid() != parent:
            log("parent exited; shutting down")
            os._exit(0)


def load_model(model_path: str) -> None:
    global MODEL, MODEL_PATH
    from mlx_audio.tts.utils import load_model as load_tts

    log(f"loading model from {model_path}")
    MODEL = load_tts(model_path)
    MODEL_PATH = model_path
    log("model loaded")


def synthesize(payload: dict) -> dict:
    if MODEL is None:
        raise RuntimeError("El modelo aún no está cargado.")

    text = (payload.get("text") or "").strip()
    if not text:
        raise ValueError("El texto está vacío.")

    language = LANGUAGE_MAP.get(str(payload.get("language", "auto")), "None")
    steps = max(4, min(64, int(payload.get("num_steps", 32))))
    guidance = float(payload.get("guidance_scale", 2.0))
    instruct = (payload.get("instruct") or "").strip() or "None"
    ref_text = (payload.get("ref_text") or "").strip() or None
    ref_audio = (payload.get("ref_audio") or "").strip() or None
    duration_s = payload.get("duration_s")
    duration_s = float(duration_s) if duration_s else None

    kwargs = {
        "text": text,
        "language": language,
        "num_steps": steps,
        "guidance_scale": guidance,
        "instruct": instruct,
    }
    if duration_s:
        kwargs["duration_s"] = duration_s
    if ref_audio:
        kwargs["ref_audio"] = ref_audio
        if ref_text:
            kwargs["ref_text"] = ref_text

    with MODEL_LOCK:
        results = list(MODEL.generate(**kwargs))
        if not results:
            raise RuntimeError("El modelo no devolvió audio.")
        result = results[0]
        audio = np.array(result.audio, dtype=np.float32)
        sample_rate = int(result.sample_rate)
        duration = len(audio) / sample_rate

        buffer = io.BytesIO()
        audio_write(buffer, audio, sample_rate, format="WAV")
        encoded = base64.b64encode(buffer.getvalue()).decode("ascii")

    return {
        "audio_b64": encoded,
        "sample_rate": sample_rate,
        "duration": round(duration, 3),
        "language": language,
        "num_steps": steps,
    }


class Handler(BaseHTTPRequestHandler):
    server_version = "JimmkarriEngine/0.1"

    def log_message(self, fmt, *args):
        log(f"{self.address_string()} - {fmt % args}")

    def _json(self, status: int, payload: dict) -> None:
        raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        if self.path == "/health":
            self._json(
                200,
                {
                    "status": "ok" if MODEL is not None else "loading",
                    "backend": "mlx",
                    "device": "apple-silicon",
                    "model": MODEL_PATH,
                },
            )
            return
        self._json(404, {"error": "not found"})

    def do_POST(self):
        if self.path != "/generate":
            self._json(404, {"error": "not found"})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            raw = self.rfile.read(length)
            payload = json.loads(raw.decode("utf-8"))
            log(f"generate {len(payload.get('text', ''))} chars")
            result = synthesize(payload)
            self._json(200, result)
        except Exception as exc:  # noqa: BLE001
            traceback.print_exc()
            self._json(500, {"error": str(exc)})


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", required=True)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--host", default="127.0.0.1")
    args = parser.parse_args()

    threading.Thread(target=watch_parent, daemon=True).start()
    load_model(args.model)
    server = ThreadingHTTPServer((args.host, args.port), Handler)
    log(f"engine listening on http://{args.host}:{args.port}")
    server.serve_forever()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
