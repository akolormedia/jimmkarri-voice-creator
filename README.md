# Jimmkarri Voice Creator

**Local, offline voice cloning and voice design for macOS Apple Silicon.**

A lightweight desktop app built with Tauri, Rust and Leptos for
[OmniVoice](https://github.com/k2-fsa/OmniVoice). No cloud, no telemetry, no
account: models are downloaded once during onboarding and everything runs on
your Mac.

[![CI](https://github.com/akolormedia/jimmkarri-voice-creator/actions/workflows/ci.yml/badge.svg)](https://github.com/akolormedia/jimmkarri-voice-creator/actions/workflows/ci.yml)

![Jimmkarri Voice Creator — shell](docs/assets/slice-1.png)

> **Status: Slice 2 — Onboarding, terms and model manager.** The onboarding
> flow, CC-BY-NC gate, HuggingFace cache detection and resumable model download
> are implemented. Synthesis is still a mock until the engine slice lands. See
> [PLAN.md](PLAN.md) for the full roadmap.

| Onboarding | Model installation |
|---|---|
| ![Onboarding](docs/assets/onboarding.png) | ![Model installation](docs/assets/model-download.png) |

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
- **Long-form friendly:** auto-segmentation, per-segment regeneration, final
  merge and ETA (planned slices 7–8).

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
crates/core/        Shared domain types (engine status, future models)
ui/                 Leptos frontend
  src/app.rs        Shell: top bar, sidebar, editor, settings
  src/bridge.rs     Tauri invoke bridge with browser fallback
  src/icons.rs      Inline SVG icons
  styles/           Tailwind entry + design system
src-tauri/          Tauri desktop app, commands, bundle config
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
| 2 | Onboarding, terms, model manager | 🚧 In review |
| 3 | Real engine + health/logs/restart | Next |
| 4 | Voices: record, trim, transcribe, consent | Planned |
| 5 | Synthesis, language, precise controls | Planned |
| 6 | History of final audios | Planned |
| 7 | Segments, regenerate, merge, export | Planned |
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
