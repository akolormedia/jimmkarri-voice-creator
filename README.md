# Lukuma Voice Creator

<img src="docs/assets/logo-lucuma.png" width="96" alt="Lukuma lúcuma logo" align="right">

**Local, offline voice cloning and voice design for macOS Apple Silicon.**

A lightweight desktop app built with Tauri, Rust and Leptos for
[OmniVoice](https://github.com/k2-fsa/OmniVoice). No cloud, no telemetry, no
account: models are downloaded once during onboarding and everything runs on
your Mac.

[![CI](https://github.com/akolormedia/lukuma-voice-creator/actions/workflows/ci.yml/badge.svg)](https://github.com/akolormedia/lukuma-voice-creator/actions/workflows/ci.yml)

![Lukuma Voice Creator — voice library and per-voice history](docs/assets/voices.png)

> **Status: Alpha `0.1.0-alpha.1` — packaging and release.** Onboarding, the MLX engine,
> voices, history and offline ASR are in place. Projects live in
> `~/Documents/Lukuma Projects` as **PLF-A 1.0** `.plfa` files with Media,
> multiple channels and an interactive timeline: drag, trim, split, snapping,
> fades, playhead, preview, 1×–4× zoom, generation with saved voices (kept
> inside the project) and WAV export. Every synthesis measures its real RTF and
> shows a calibrated per-segment/total ETA with live progress. The top bar shows
> real CPU/GPU/RAM and macOS thermal pressure. Settings manage local model
> packs, the export folder, app logs and a light theme (beta). The release
> pipeline builds a branded DMG with hardened runtime/entitlements and optional
> signing/notarization, while engine/ASR packs update separately. See
> [PLAN.md](PLAN.md) and [docs/RELEASE.md](docs/RELEASE.md).
>
> Existing installs migrate automatically on first launch: voices, history,
> ASR/engine data and projects move from the previous bundle id to
> `com.lukuma.voicecreator` and `~/Documents/Lukuma Projects`.

| Onboarding | Model installation |
|---|---|
| ![Onboarding](docs/assets/onboarding.png) | ![Model installation](docs/assets/model-download.png) |

| New voice: clone or design | Voice cloning |
|---|---|
| ![Add a voice](docs/assets/new-voice.png) | ![Clone a voice](docs/assets/clone-voice.png) |

| Design a voice | Real history |
|---|---|
| ![Design a voice](docs/assets/design-voice.png) | ![History](docs/assets/history.png) |

| Offline models and ASR | Segmented generation |
|---|---|
| ![Settings and ASR](docs/assets/settings.png) | ![Segmented generation](docs/assets/segments.png) |

| Calibrated ETA | Live progress by segment |
|---|---|
| ![Calibrated ETA](docs/assets/calibration.png) | ![Generation progress](docs/assets/eta-progress.png) |

| Real system monitor | Live GPU load during synthesis |
|---|---|
| ![System monitor](docs/assets/monitor.png) | ![GPU load](docs/assets/monitor-load.png) |

| Settings, model packs and audio | Light theme (beta) |
|---|---|
| ![Settings](docs/assets/settings-preferences.png) | ![Light theme](docs/assets/light-theme.png) |

| Generate inside a project | Export the project mix |
|---|---|
| ![Generate in project](docs/assets/project-generate.png) | ![Export WAV](docs/assets/project-export.png) |

| Project list | Interactive PLF-A timeline with snap, fades and inspector |
|---|---|
| ![Projects](docs/assets/projects.png) | ![PLF-A timeline](docs/assets/timeline.png) |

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
  per-voice clip history and a PLF-A project timeline with drag, trim, split,
  snapping, fades and mixed preview.

## Planned features (v1)

- **Voices:** clone from a 3–10 s reference or design with attributes; name,
  type icon and per-voice history.
- **History:** global list plus a filtered history inside each voice.
- **Projects:** PLF-A 1.0 audio timelines with a Media window, multiple channels,
  drag/trim/split, snapping, fades, playhead preview and 1×–4× zoom. Generate
  with saved voices directly into the project and export the mixed WAV.
- **Segments:** automatic splitting; each voice segment becomes a reusable clip.
  Merge/mix happens in the project timeline.
- **Language selector:** Auto + the languages supported by the model/UI.
- **Precise parameters:** speed (0.5–2.0, step 0.01), steps (4–64), guidance
  (0–4, step 0.1), presets Fast/Normal/High.
- **ETA:** automatic RTF calibration from real syntheses, per-segment/total
  estimates, and live remaining-time progress. Manual recalibration is available
  in the editor and settings.
- **System status:** engine health dot plus live CPU, GPU, RAM and macOS thermal
  pressure (`sysinfo` + IOReg + `NSProcessInfo`). Raw SMC temperatures require
  privileged access and are intentionally not queried.
- **Settings:** installed models with size/path, import of local OmniVoice/ASR
  packs, export folder, app/engine logs, ETA calibration, and dark/light themes.
- **Onboarding:** CC-BY-NC terms and voice-consent gate before model download.
- **Export:** project WAV + M4A (MP3 when ffmpeg is available).
- **Distribution:** branded DMG, hardened runtime, audio-input/JIT entitlements,
  and a release script for Developer ID signing and notarization. The MLX engine
  and model packs are versioned separately and update from local packs.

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
    `~/Library/Application Support/com.lukuma.voicecreator/models`.
- **Settings** now shows the real model state, size, path, terms status and
  buttons to open the models folder, reopen onboarding or remove a managed copy.
- Browser development falls back to an in-memory mock so the onboarding flow can
  be exercised without Tauri.

## Implemented in Slice 8

- **PLF-A 1.0 crate** (`crates/lukuma-plfa`): parser, canonical writer and validator
  for the audio timeline format; unknown fields are preserved.
- **Projects** stored in `~/Documents/Lukuma Projects/<slug>/`:
  - `<slug>.plfa` + `assets/`;
  - create, list, open, save, reveal and delete;
  - a `title:` header extension for human-friendly names;
  - validation errors surfaced in the UI.
- **Media window**:
  - import audio normalized by the sidecar (`/audio/normalize`) to 24 kHz mono;
  - add clips from the global history, copying the WAV into `assets/`;
  - provenance fields in `CLIPS:` (`name`, `text`, `lang`, `mode`, `steps`,
    `guidance`) preserved for AI;
  - audition, usage count and delete-with-confirmation (unused only).
- **Channels**:
  - every project starts with `L1`;
  - add/remove channels, mute and gain per channel;
  - add media to the active channel at its end; clips render as timed blocks.
- **PLF-A autosave** after every project edit; each project is self-contained.
- Engine endpoint `POST /audio/normalize`.
- Tests for parser/writer/validator and project UI flows.

## Implemented in Slice 7

- **Unified New Voice wizard**:
  - choose **Clonar** or **Diseñar**;
  - both require a name and language;
  - cloning keeps the audio/consent flow; designing stores a preset and
    editable design attributes (`instruct`), with no reference audio.
- **Voice library icons**: microphone for cloned voices, sparkles for designed
  voices, with the kind shown in the metadata.
- **Per-voice history**: the voice editor shows the clips generated with that
  voice (inline player, reuse, reveal and delete), while the global **Historial**
  tab remains.
- **No merge inside a voice**: each generated segment is saved as its own clip
  with a shared `batch_id`; merging/mixing is reserved for the project timeline.
- **Design tab removed**: generation uses the selected voice automatically,
  whether cloned or designed.
- **Migration**: existing voices load as `cloned`, and old history entries remain
  visible in the global list and in their voice filter when they have a
  `voice_id`.
- Settings diagnostic audio now plays in the Settings modal.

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
- **Merge in Rust** (`hound`) with sample-rate/channel validation and WAV
  export. Slice 6 merged inside the voice; **Slice 7 removed that UI** and keeps
  the primitives for the project mixer.
- Text and settings changes mark or clear stale audio, so the history metadata
  matches what was actually generated.

## Implemented in Slice 5

- **Real history of final audios** (global; Slice 7 added the per-voice view):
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
  `~/Library/Application Support/com.lukuma.voicecreator/voices`:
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
- The timeline is still basic: media is appended to the end of the active
  channel; drag, trim, split, snapping, fades, preview and export arrive in
  Slices 9–10.
- Generating audio inside a project (with existing voices) is Slice 10; for now
  use the voice editor and **Añadir del historial**.
- Media provenance fields in `CLIPS:` are a forward-compatible PLF-A extension;
  a formal spec update will follow.
- Voice history entries are individual clips; grouping by `batch_id` in the UI
  is still pending.
- Recording needs an input microphone; this Mac mini has none, so import is the
  verified path.
- Trimming is automatic (first 10 s); a manual waveform trimmer is planned.
- The speed slider is UI-only until a later slice.
- ETA is still heuristic.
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
| Storage | JSON indexes + WAV files (SQLite planned) |
| Engine | MLX-Audio + `mlx-community/OmniVoice-bf16` |
| ASR | Qwen3-ASR 0.6B (MLX, optional) |
| Monitoring | `macmon` + `sysinfo` |

## Repository layout

```
crates/lukuma-core/        Shared domain types (engine, voices, projects)
crates/lukuma-plfa/        PLF-A 1.0 parser, writer and validator
ui/                 Leptos frontend
  src/app.rs        Shell: voices, history, projects, Media, timeline
  src/bridge.rs     Tauri invoke bridge with browser fallback
  src/icons.rs      Inline SVG icons
  styles/           Tailwind entry + design system
src-tauri/          Tauri desktop app, engine/voice/history/project managers
  Info.plist        macOS microphone usage description
  entitlements.plist  Audio input + JIT entitlements
  dmg/              Branded DMG background
engine/             Python MLX sidecar (TTS + voice prep + ASR + normalize)
scripts/            Dev helpers + macOS release script
docs/adr/           Architecture decision records
docs/assets/        Screenshots
docs/RELEASE.md     Signing, notarization, engine packs and QA
spike/              Spike 0 scripts and results
PLAN.md             Detailed roadmap and decisions
```

## Development

### Requirements

- macOS 13.5+ on Apple Silicon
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
cargo tauri build                       # release .app + .dmg
```

The DMG uses `src-tauri/dmg/background.png` and places the app next to
`/Applications`. For signing, notarization and the engine-pack distribution
checklist, see [docs/RELEASE.md](docs/RELEASE.md). The short version:

```bash
APPLE_SIGNING_IDENTITY="Developer ID Application: ..." \
APPLE_ID="you@example.com" APPLE_TEAM_ID="TEAMID" \
APPLE_PASSWORD="app-specific-password" NOTARIZE=1 \
./scripts/release_macos.sh
```

The MLX engine is **not embedded** in the `.app`; install/update it from
**Ajustes → Motor → Instalar/actualizar engine pack…**.

### Checks

```bash
cargo check --manifest-path crates/lukuma-core/Cargo.toml
cargo check --manifest-path ui/Cargo.toml --target wasm32-unknown-unknown
cargo check --manifest-path src-tauri/Cargo.toml
cargo test  --manifest-path crates/lukuma-core/Cargo.toml
cargo test  --manifest-path src-tauri/Cargo.toml
```

To replay onboarding during development:

```bash
rm -rf "$HOME/Library/Application Support/com.lukuma.voicecreator"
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
| 6 | Segments, regenerate, reorder, merge, export | ✅ Merged |
| 7 | Voices 2.0: clone/design wizard, icons, per-voice history | ✅ Merged |
| 8 | PLF-A projects + media window + channels | ✅ Merged |
| 9 | Timeline: drag, trim, split, snapping, fades, preview | ✅ Merged |
| 10 | Generate in project + mixer/export + zoom | ✅ Merged |
| 11 | ETA calibration and live progress | ✅ Merged |
| 12 | Real CPU/GPU/RAM + thermal monitor | ✅ Merged |
| 13 | Settings, model packs, export folder, themes | ✅ Merged |
| 14 | Packaging, signing, DMG, engine/ASR packs | ✅ Merged |
| 15 | Alpha release `0.1.0-alpha.1` + lúcuma branding | 🚧 In review |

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
