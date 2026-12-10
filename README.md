# Jimmkarri Voice Creator

**Local, offline voice cloning and voice design for macOS Apple Silicon.**

A lightweight desktop app built with Tauri, Rust and Leptos for
[OmniVoice](https://github.com/k2-fsa/OmniVoice). No cloud, no telemetry, no
account: models are downloaded once during onboarding and everything runs on
your Mac.

[![CI](https://github.com/akolormedia/jimmkarri-voice-creator/actions/workflows/ci.yml/badge.svg)](https://github.com/akolormedia/jimmkarri-voice-creator/actions/workflows/ci.yml)

![Jimmkarri Voice Creator — shell](docs/assets/slice-1.png)

> **Status: Slice 6 — Real segments.** Onboarding, model manager, the MLX
> sidecar, voices, cloning, history and offline ASR are in place. Long texts are
> now split automatically, generated segment by segment, and can be regenerated,
> reordered, merged and exported as WAV. Per-voice history and ETA are next.
> See [PLAN.md](PLAN.md) for the full roadmap.

| Onboarding | Model installation |
|---|---|
| ![Onboarding](docs/assets/onboarding.png) | ![Model installation](docs/assets/model-download.png) |

![Real MLX synthesis in the desktop app](docs/assets/slice-3.png)

| New voice | Voice cloning |
|---|---|
| ![Add a voice](docs/assets/slice-4-new-voice.png) | ![Clone a voice](docs/assets/slice-4.png) |

| Real history | Offline ASR model |
|---|---|
| ![History](docs/assets/slice-5.png) | ![ASR model](docs/assets/slice-5-asr.png) |

![Segmented generation](docs/assets/slice-6.png)

## Why

- **Local and private:** voice references and generated audio never leave the Mac.
- **Lightweight:** Tauri uses the system WebView; the app binary stays small and
  models are downloaded separately.
- **Fast on Apple Silicon:** the inference spike selected **MLX-Audio** over
  PyTorch/MPS and Rust/Candle/Metal. MLX was the only backend close to real-time
  (RTF ~0.97–1.11 vs 2.4 and ~6.1 respectively). Details in
  [`docs/adr/0001-backend-spike.md`](docs/adr/0001-backend-spike.md) and
  [`spike/RESULTS.md`](spike/RESULTS.md).
- **Precise but minimal:** clean dark UI, exact numeric controls when you need
  them, presets when you don't.
- **Long-form friendly:** automatic segmentation, per-segment regeneration,
  reorder, merged WAV export and ETA (calibration planned).

## Planned features (v1)

- **Voices:** record/import a 3–10 s reference, trim, auto-transcribe, save with
  a name, reuse forever.
- **History:** every final audio in one unfiltered list.
- **Language selector:** Auto + 646 languages, per project/segment.
- **Precise parameters:** speed (0.5–2.0, step 0.01), steps (4–64), guidance
  (0–4, step 0.1), presets Fast/Normal/High.
- **Segments:** automatic sentence splitting, per-segment regenerate/reorder,
  merge to a final track.
- **ETA:** hardware detection + calibration + live RTF.
- **System status:** engine health dot and CPU/GPU/RAM meters (`macmon`).
- **Settings:** installed models with size/path, future model packs, logs.
- **Onboarding:** CC-BY-NC terms and voice-consent gate before model download.
- **Export:** WAV + M4A (MP3 when ffmpeg is available).

## Implemented in Slice 2

- **Onboarding** in four steps: welcome, terms, model installation, ready.
- **Terms gate** for CC-BY-NC, ethical use and voice consent. Acceptance is
  versioned and stored in the app data directory; the backend refuses downloads
  and completion without it.
- **Model manager**:
  - detects an existing HuggingFace cache and offers **“Usar este modelo”**
    instead of downloading again;
  - resumable downloads with `.part` files and HTTP Range;
  - exact sizes from the HF API and **SHA-256 verification** of the large
    weights;
  - app-managed model directory under
    `~/Library/Application Support/com.jimmkarri.voicecreator/models`.
- **Settings** now shows the real model state, size, path, terms status and
  buttons to open the models folder, reopen onboarding or remove a managed copy.
- Browser development falls back to an in-memory mock so the onboarding flow can
  be exercised without Tauri.

## Implemented in Slice 6

- **Automatic segmentation** of the editor text: explicit line breaks, sentence
  endings and long paragraphs are split into generation units.
- **Segment-by-segment generation** with the selected voice:
  - visible progress and status per segment;
  - native player per segment once generated;
  - **Regenerar** re-synthesizes only that segment;
  - **Subir/Bajar** reorders segments and keeps the editor text in sync;
  - changing the text invalidates the generated audio; changing voice or
    language resets it.
- **Merge in Rust** (`hound`) with sample-rate/channel validation, one final WAV
  and a single history entry. If a segment is regenerated or reordered, the
  primary action becomes **Unir y guardar**.
- **Export** the final WAV to `~/Downloads` with a safe, deduplicated filename;
  available in Crear and Diseñar.
- Text and settings changes mark or clear stale audio, so the history metadata
  matches what was actually generated.

## Implemented in Slice 5

- **Real history of final audios** (global for now; per-voice history is
  planned for Slice 7):
  - every successful synthesis from Crear/Diseñar is saved automatically as
    WAV with title, full text, voice, language, steps, guidance and duration;
  - sidebar list with local date/time, inline native player, **Reusar**
    (restores text, language, steps, guidance and the original voice),
    **Revelar** in Finder and delete with in-app confirmation;
  - files live in `Application Support/.../history` with a `history.json`
    index; “Probar motor” diagnostics are not saved.
- **ASR model manager:**
  - Settings shows **Qwen3 ASR 0.6B (Apache-2.0, ~1 GB)** with real state and
    path;
  - resumable download with HTTP Range, exact sizes and SHA-256 verification;
  - can reuse an existing HuggingFace cache or delete the managed copy;
  - the sidecar receives `--asr <path>` and transcribes locally; once the model
    is installed or cached, **automatic voice transcription works offline**;
  - without ASR, the user can still write the reference transcript manually.

## Implemented in Slice 4

- **Voice library** persisted in
  `~/Library/Application Support/com.jimmkarri.voicecreator/voices`:
  - record with the microphone or import WAV/MP3/M4A/FLAC;
  - automatic mono/24 kHz conversion and trim to the first 10 s;
  - automatic transcription with **Qwen3-ASR 0.6B (8-bit)** when no reference
    text is provided;
  - explicit consent checkbox before a voice is saved;
  - select, preview the reference and delete voices (with in-app confirmation).
- **Real cloning in Crear**: the selected voice reference and transcript are
  sent to the MLX engine, so “Sintetizar audio” clones that voice locally.
  “Voz automática” remains available.
- **Engine endpoint** `POST /voice/prepare` for decode/trim/ASR, plus
  `--asr`/cached-model handling in the sidecar.
- **Microphone permission** declared in `src-tauri/Info.plist`
  (`NSMicrophoneUsageDescription`) and clear errors for missing microphones or
  denied permissions.

## Implemented in Slice 3

- Local **MLX sidecar** (`engine/server.py`):
  - loads the OmniVoice model once;
  - `GET /health` and `POST /generate`;
  - serialized generations, JSON/base64 WAV response;
  - parent-process watchdog so it never survives the app.
- **Tauri engine manager**:
  - starts the engine on onboarding completion or app launch;
  - status dot (`Stopped`, `Starting`, `Ready`, `Generating`, `Error`);
  - logs in `~/Library/Application Support/.../logs/engine.log`;
  - restart and “Probar motor” diagnostic in Settings;
  - stops the sidecar on exit.
- **Real synthesis** attached to the editor: auto voice and voice design,
  language, steps and guidance. The result is played inline with a native
  audio player.
- **Engine pack** for development installed with
  `./scripts/install_engine_dev.sh /tmp/mlx-omni`; production installation will
  be part of packaging.

### Current limitations

- ASR is optional (~1 GB) and installed from Settings; onboarding still
  downloads only the TTS weights. Without ASR, write the transcript manually.
- Recording needs an input microphone; this Mac mini has none, so the record
  path is implemented but import was the verified path.
- The history is a single global list; **per-voice history** is planned for
  Slice 7.
- Segments are not persisted individually; the history stores the merged final
  WAV.
- Reordering updates the editor text but drag-and-drop/manual segment editing is
  not implemented yet.
- Export always goes to `~/Downloads`; a native save dialog arrives with
  packaging.
- Trimming is automatic (first 10 s); a manual waveform trimmer is planned.
- The speed slider is UI-only until a later slice.
- Auto-segmentation/ETA are still previews (Slices 6–7).
- The MLX engine pack is dev-installed; the production installer/download will
  land with packaging.

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│ Tauri 2 (Rust)                                              │
│  ├─ UI: Leptos 0.8 + Tailwind + shadcn-style design tokens  │
│  ├─ Core: projects, voices, history, settings (SQLite)      │
│  ├─ Model Manager: resumable downloads, checksums, reuse    │
│  ├─ Engine Manager: health, logs, restart, cancel           │
│  ├─ Native recording: cpal + hound + rubato                 │
│  └─ Resources: macmon + sysinfo                             │
│                                                             │
│  Inference engine (separate process):                       │
│   MLX-Audio sidecar (Apple Silicon)                         │
└─────────────────────────────────────────────────────────────┘
```

The app never ships model weights. Onboarding downloads the engine pack and the
`mlx-community/OmniVoice-bf16` weights (~1.5 GB) after accepting the license.

## Tech stack

| Layer | Choice |
|---|---|
| Shell | Tauri 2 |
| UI | Leptos 0.8 (CSR/WASM) |
| Styling | Tailwind CSS 4 + shadcn-style tokens |
| Core | Rust, Serde |
| Storage | SQLite + WAV files (planned) |
| Engine | MLX-Audio + `mlx-community/OmniVoice-bf16` |
| ASR | `whisper-rs` (GGUF, planned) |
| Monitoring | `macmon` + `sysinfo` |

## Repository layout

```
crates/core/        Shared domain types (engine status, synthesis types)
ui/                 Leptos frontend
  src/app.rs        Shell: top bar, sidebar, editor, settings
  src/bridge.rs     Tauri invoke bridge with browser fallback
  src/icons.rs      Inline SVG icons
  styles/           Tailwind entry + design system
src-tauri/          Tauri desktop app, commands, engine and voice managers
  Info.plist        macOS microphone usage description
engine/             Python MLX sidecar (HTTP: TTS + voice prep + ASR)
scripts/            Dev helpers (engine pack install)
docs/adr/           Architecture decision records
docs/assets/        Screenshots
spike/              Spike 0 scripts and results
PLAN.md             Detailed roadmap and decisions
```

## Development

### Requirements

- macOS 14+ on Apple Silicon
- Xcode Command Line Tools
- Rust stable + `wasm32-unknown-unknown`
- [Trunk](https://trunkrs.dev/)
- [Tailwind CSS standalone](https://tailwindcss.com/blog/standalone-cli)
- Tauri CLI 2

```bash
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version "^2" --locked
cargo install trunk --locked
# Tailwind (Apple Silicon)
curl -L -o "$HOME/.local/bin/tailwindcss" \
  https://github.com/tailwindlabs/tailwindcss/releases/latest/download/tailwindcss-macos-arm64
chmod +x "$HOME/.local/bin/tailwindcss"
```

### Run

```bash
# UI only (browser, mock engine)
cd ui
./build-css.sh
trunk serve --port 1420

# Desktop app (starts Trunk automatically)
cargo tauri dev
```

To install the development MLX engine pack (requires a local MLX venv):

```bash
./scripts/install_engine_dev.sh /tmp/mlx-omni
```

The app starts the sidecar automatically after onboarding. Use
**Ajustes → Probar motor** for a one-click synthesis check.

### Build the app

```bash
cargo tauri build --debug --no-bundle   # fast local build
cargo tauri build                       # .app + .dmg (Slice 11)
```

### Checks

```bash
cargo check --manifest-path crates/core/Cargo.toml
cargo check --manifest-path ui/Cargo.toml --target wasm32-unknown-unknown
cargo check --manifest-path src-tauri/Cargo.toml
cargo test  --manifest-path crates/core/Cargo.toml
cargo test  --manifest-path src-tauri/Cargo.toml
```

To replay onboarding during development:

```bash
rm -rf "$HOME/Library/Application Support/com.jimmkarri.voicecreator"
cargo tauri dev
```

CI runs on Ubuntu to validate Rust/WASM/Tauri. The macOS `.app`/DMG is built
locally until the organization enables a macOS arm64 hosted runner.

## Roadmap

| Slice | Scope | Status |
|---|---|---|
| 0 | Backend spike: Rust vs MLX vs PyTorch | ✅ MLX selected |
| 1 | Tauri + Leptos shell, design system, mock engine | ✅ Merged |
| 2 | Onboarding, terms, model manager | ✅ Merged |
| 3 | Real MLX engine + health/logs/restart | ✅ Merged |
| 4 | Voices: record, trim, transcribe, consent, clone | ✅ Merged |
| 5 | History of final audios + offline ASR | ✅ Merged |
| 6 | Segments, regenerate, reorder, merge, export | 🚧 In review |
| 7 | Per-voice history (all + this voice) | Next |
| 8 | ETA calibration | Planned |
| 9 | Resource monitor (macmon) | Planned |
| 10 | Settings and model packs | Planned |
| 11 | Packaging, signing, DMG, updater | Planned |

## Licensing

- **Application code:** Apache-2.0 (see [LICENSE](LICENSE)).
- **OmniVoice weights:** **CC-BY-NC** — non-commercial use only. The app shows
  and requires accepting these terms before downloading the model. See
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- No model weights are stored in this repository.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). One branch per slice, PR with green CI
and a short demo, squash merge after approval.

## Acknowledgements

- [OmniVoice](https://github.com/k2-fsa/OmniVoice) by the k2-fsa team (code
  Apache-2.0, weights CC-BY-NC).
- [MLX-Audio](https://github.com/Blaizzy/mlx-audio) and
  [mlx-community](https://huggingface.co/mlx-community).
- [Tauri](https://tauri.app), [Leptos](https://leptos.dev),
  [Tailwind CSS](https://tailwindcss.com).
