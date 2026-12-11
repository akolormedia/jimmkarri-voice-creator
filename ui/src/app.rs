use gloo_timers::callback::{Interval, Timeout};
use leptos::prelude::*;
use lukuma_core::{
    AppState, Calibration, CreateDesignedVoiceRequest, CreateVoiceRequest, DownloadProgress,
    EngineState, EngineStatus, Entry, HistoryEntry, ModelState, Preferences, ProjectData,
    ProjectSummary, Severity, SynthMeta, SynthRequest, SystemMetrics, TrackType, VoiceKind,
    VoiceProfile, ASR_ID, TERMS_VERSION,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::bridge;
use crate::icons::*;

fn apply_theme(theme: &str) {
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        if let Some(root) = document.document_element() {
            let _ = root.set_attribute("data-theme", theme);
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1_000_000_000.0 {
        format!("{:.2} GB", bytes / 1_000_000_000.0)
    } else if bytes >= 1_000_000.0 {
        format!("{:.1} MB", bytes / 1_000_000.0)
    } else {
        format!("{:.0} KB", bytes / 1_000.0)
    }
}

fn history_date(created: &str) -> String {
    match (created.get(5..7), created.get(8..10), created.get(11..16)) {
        (Some(month), Some(day), Some(time)) => format!("{day}/{month} {time}"),
        _ => created.to_string(),
    }
}

fn track_class(track: TrackType) -> &'static str {
    match track {
        TrackType::Vox => "clip-block vox",
        TrackType::Dlg => "clip-block dlg",
        TrackType::Mus => "clip-block mus",
        TrackType::Amb => "clip-block amb",
        TrackType::Sfx => "clip-block sfx",
        TrackType::Aud => "clip-block aud",
        TrackType::Tag => "clip-block tag",
        TrackType::Usr => "clip-block usr",
    }
}

fn track_label(track: TrackType) -> &'static str {
    match track {
        TrackType::Vox => "VOX",
        TrackType::Dlg => "DLG",
        TrackType::Mus => "MUS",
        TrackType::Amb => "AMB",
        TrackType::Sfx => "SFX",
        TrackType::Aud => "AUD",
        TrackType::Tag => "TAG",
        TrackType::Usr => "USR",
    }
}

const MIN_CLIP_SECONDS: f64 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    Move,
    TrimStart,
    TrimEnd,
    FadeIn,
    FadeOut,
}

#[derive(Clone)]
struct ClipDrag {
    mode: DragMode,
    index: usize,
    start_x: f64,
    start_y: f64,
    started: bool,
    track_width: f64,
    span: f64,
    orig_in: f64,
    orig_out: f64,
    cur_in: f64,
    cur_out: f64,
    orig_fade_in: f32,
    orig_fade_out: f32,
    cur_fade_in: f32,
    cur_fade_out: f32,
    gain: f32,
    lane: String,
    bound_lo: f64,
    bound_hi: f64,
    edges: Vec<f64>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn round2f(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

fn snap_time(value: f64, edges: &[f64], threshold: f64) -> f64 {
    let mut best = value;
    let mut best_delta = threshold;
    let grid = (value * 20.0).round() / 20.0;
    let grid_delta = (grid - value).abs();
    if grid_delta <= best_delta {
        best = grid;
        best_delta = grid_delta;
    }
    for edge in edges {
        let delta = (edge - value).abs();
        if delta < best_delta {
            best = *edge;
            best_delta = delta;
        }
    }
    best
}

fn apply_drag(drag: &mut ClipDrag, dt: f64, snapping: bool, threshold: f64) {
    match drag.mode {
        DragMode::Move => {
            let duration = drag.orig_out - drag.orig_in;
            let mut value = drag.orig_in + dt;
            if snapping {
                value = snap_time(value, &drag.edges, threshold);
            }
            let max = (drag.bound_hi - duration).max(drag.bound_lo);
            let value = value.clamp(drag.bound_lo, max);
            drag.cur_in = round2(value);
            drag.cur_out = round2(value + duration);
        }
        DragMode::TrimStart => {
            let mut value = drag.orig_in + dt;
            if snapping {
                value = snap_time(value, &drag.edges, threshold);
            }
            drag.cur_in = round2(value.clamp(drag.bound_lo, drag.bound_hi));
            drag.cur_out = drag.orig_out;
        }
        DragMode::TrimEnd => {
            let mut value = drag.orig_out + dt;
            if snapping {
                value = snap_time(value, &drag.edges, threshold);
            }
            drag.cur_out = round2(value.clamp(drag.bound_lo, drag.bound_hi));
            drag.cur_in = drag.orig_in;
        }
        DragMode::FadeIn => {
            let duration = (drag.orig_out - drag.orig_in).max(0.0) as f32;
            let max = (duration - drag.orig_fade_out).max(0.0);
            drag.cur_fade_in = round2f((drag.orig_fade_in + dt as f32).clamp(0.0, max));
        }
        DragMode::FadeOut => {
            let duration = (drag.orig_out - drag.orig_in).max(0.0) as f32;
            let max = (duration - drag.orig_fade_in).max(0.0);
            drag.cur_fade_out = round2f((drag.orig_fade_out - dt as f32).clamp(0.0, max));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn begin_clip_drag(
    ev: &web_sys::PointerEvent,
    mode: DragMode,
    index: usize,
    entry: &Entry,
    lane: &str,
    span: f64,
    _clip_duration: f64,
    bound_lo: f64,
    bound_hi: f64,
    edges: Vec<f64>,
    drag: RwSignal<Option<ClipDrag>>,
    selected: RwSignal<Option<usize>>,
) {
    ev.prevent_default();
    ev.stop_propagation();
    let Some(target) = ev
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let clip = target
        .closest(".clip-block")
        .ok()
        .flatten()
        .unwrap_or_else(|| target.clone());
    let width = target
        .closest(".lane-track")
        .ok()
        .flatten()
        .map(|track| track.client_width() as f64)
        .unwrap_or(0.0)
        .max(1.0);
    let _ = clip.set_pointer_capture(ev.pointer_id());
    selected.set(Some(index));
    drag.set(Some(ClipDrag {
        mode,
        index,
        start_x: ev.client_x() as f64,
        start_y: ev.client_y() as f64,
        started: false,
        track_width: width,
        span,
        orig_in: entry.in_point,
        orig_out: entry.out_point,
        cur_in: entry.in_point,
        cur_out: entry.out_point,
        orig_fade_in: entry.fade_in,
        orig_fade_out: entry.fade_out,
        cur_fade_in: entry.fade_in,
        cur_fade_out: entry.fade_out,
        gain: entry.gain,
        lane: lane.to_string(),
        bound_lo,
        bound_hi,
        edges,
    }));
}

fn event_targets_clip(ev: &web_sys::MouseEvent) -> bool {
    ev.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| element.closest(".clip-block").ok().flatten())
        .is_some()
}

fn event_ratio(ev: &web_sys::MouseEvent) -> Option<f64> {
    let target = ev.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let rect = target.get_bounding_client_rect();
    if rect.width() <= 0.0 {
        return None;
    }
    Some(((ev.client_x() as f64 - rect.left()) / rect.width()).clamp(0.0, 1.0))
}

fn model_label(state: ModelState) -> &'static str {
    match state {
        ModelState::Missing => "Pendiente",
        ModelState::Cached => "En caché",
        ModelState::Installed => "Instalado",
        ModelState::Downloading => "Descargando",
        ModelState::Error => "Error",
    }
}

fn model_badge(state: ModelState) -> &'static str {
    match state {
        ModelState::Installed | ModelState::Cached => "ok",
        ModelState::Downloading => "warn",
        ModelState::Error => "err",
        ModelState::Missing => "muted",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Voices,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Voices,
    Projects,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SegmentStatus {
    Idle,
    Generating,
    Ready,
    Error,
}

#[derive(Clone, PartialEq)]
struct SegmentState {
    text: String,
    audio_b64: Option<String>,
    duration: f64,
    status: SegmentStatus,
}

impl SegmentState {
    fn new(text: String) -> Self {
        Self {
            text,
            audio_b64: None,
            duration: 0.0,
            status: SegmentStatus::Idle,
        }
    }
}

const LANGS: [(&str, &str); 7] = [
    ("auto", "Auto"),
    ("es", "Español"),
    ("en", "English"),
    ("pt", "Português"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("zh", "中文"),
];

const PRESETS: [(&str, &str); 6] = [
    ("Aleatoria", ""),
    ("Mujer joven", "female, young adult"),
    ("Hombre joven", "male, young adult"),
    ("Mujer adulta, tono grave", "female, middle-aged, low pitch"),
    ("Hombre adulto, tono grave", "male, middle-aged, low pitch"),
    ("Susurro de mujer", "female, whisper"),
];

const TAGS: [(&str, &str); 6] = [
    ("", "Insertar etiqueta"),
    ("[laughter]", "[laughter]"),
    ("[sigh]", "[sigh]"),
    ("[question-en]", "[question-en]"),
    ("[surprise-oh]", "[surprise-oh]"),
    ("[dissatisfaction-hnn]", "[dissatisfaction-hnn]"),
];

fn split_segments(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        let len = current.chars().count();
        if ch == '\n' || (matches!(ch, '.' | '!' | '?') && len >= 55) {
            out.push(current.trim().to_string());
            current.clear();
        } else if len >= 140 {
            if let Some(pos) = current.rfind(' ') {
                let rest = current.split_off(pos + 1);
                out.push(current.trim().to_string());
                current = rest;
            }
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

#[derive(Clone, Copy, PartialEq)]
struct GenerationProgress {
    done: usize,
    total: usize,
    percent: f64,
    remaining: f64,
}

#[component]
pub fn App() -> impl IntoView {
    let section = RwSignal::new(Section::Voices);
    let side_tab = RwSignal::new(SideTab::Voices);
    let selected_voice = RwSignal::new(Option::<String>::None);
    let settings_open = RwSignal::new(false);
    let params_open = RwSignal::new(false);
    let status = RwSignal::new(EngineStatus::mock_ready());
    let metrics = RwSignal::new(SystemMetrics::default());
    let app_state = RwSignal::new(Option::<AppState>::None);
    let loaded = RwSignal::new(false);

    let projects = RwSignal::new(Vec::<ProjectSummary>::new());
    let open_project = RwSignal::new(Option::<ProjectData>::None);
    let project_busy = RwSignal::new(false);
    let project_error = RwSignal::new(String::new());
    let new_project_open = RwSignal::new(false);
    let new_project_name = RwSignal::new(String::new());
    let new_project_context = RwSignal::new(String::new());
    let project_history_picker_open = RwSignal::new(false);
    let project_delete_target = RwSignal::new(Option::<ProjectSummary>::None);
    let media_delete_target = RwSignal::new(Option::<(String, String)>::None);
    let active_lane = RwSignal::new("L1".to_string());
    let project_media_audio = RwSignal::new(Option::<String>::None);
    let project_media_playing = RwSignal::new(None::<String>);
    let selected_entry = RwSignal::new(Option::<usize>::None);
    let playhead = RwSignal::new(0.0f64);
    let snap_enabled = RwSignal::new(true);
    let clip_drag = RwSignal::new(Option::<ClipDrag>::None);
    let preview_src = RwSignal::new(Option::<String>::None);
    let preview_busy = RwSignal::new(false);
    let preview_playing = RwSignal::new(false);
    let preview_audio = NodeRef::<leptos::html::Audio>::new();
    let timeline_zoom = RwSignal::new(1.0f64);
    let project_notice = RwSignal::new(String::new());
    let project_generate_open = RwSignal::new(false);
    let project_gen_voice = RwSignal::new(Option::<String>::None);
    let project_gen_language = RwSignal::new("auto".to_string());
    let project_gen_text = RwSignal::new(String::new());
    let project_gen_steps = RwSignal::new(32.0f64);
    let project_gen_guidance = RwSignal::new(2.0f64);
    let project_gen_busy = RwSignal::new(false);
    let project_gen_error = RwSignal::new(String::new());

    let voices = RwSignal::new(Vec::<VoiceProfile>::new());
    let voice_modal_open = RwSignal::new(false);
    let voice_draft_kind = RwSignal::new(Option::<VoiceKind>::None);
    let voice_name = RwSignal::new(String::new());
    let voice_language = RwSignal::new("es".to_string());
    let voice_ref_text = RwSignal::new(String::new());
    let voice_consent = RwSignal::new(false);
    let voice_audio_input = RwSignal::new(Option::<bridge::AudioInput>::None);
    let voice_error = RwSignal::new(String::new());
    let voice_busy = RwSignal::new(false);
    let voice_recording = RwSignal::new(false);
    let voice_sample_src = RwSignal::new(Option::<String>::None);
    let voice_preset = RwSignal::new("Mujer joven".to_string());
    let voice_instruct = RwSignal::new("female, young adult".to_string());
    let delete_target = RwSignal::new(Option::<VoiceProfile>::None);

    let history_entries = RwSignal::new(Vec::<HistoryEntry>::new());
    let history_audio_src = RwSignal::new(Option::<String>::None);
    let history_selected = RwSignal::new(Option::<String>::None);
    let history_delete_target = RwSignal::new(Option::<HistoryEntry>::None);
    let voice_history_audio = RwSignal::new(Option::<String>::None);
    let voice_history_selected = RwSignal::new(Option::<String>::None);

    let asr_busy = RwSignal::new(false);
    let asr_progress = RwSignal::new(DownloadProgress::default());

    let text = RwSignal::new(String::new());
    let segment_states = RwSignal::new(Vec::<SegmentState>::new());
    let skip_text_sync = RwSignal::new(Option::<String>::None);

    let language = RwSignal::new("auto".to_string());
    let tag = RwSignal::new("".to_string());
    let speed = RwSignal::new(1.0f64);
    let steps = RwSignal::new(32.0f64);
    let guidance = RwSignal::new(2.0f64);
    let busy = RwSignal::new(false);
    let ui_message =
        RwSignal::new("Elige una voz guardada o crea una nueva para empezar.".to_string());
    let diagnostic_audio = RwSignal::new(Option::<String>::None);
    let engine_logs_text = RwSignal::new(String::new());
    let calibration = RwSignal::new(Calibration::default());
    let calibration_busy = RwSignal::new(false);
    let calibration_status = RwSignal::new(String::new());
    let gen_progress = RwSignal::new(Option::<GenerationProgress>::None);
    let preferences = RwSignal::new(Preferences::default());
    let pack_busy = RwSignal::new(false);
    let pack_status = RwSignal::new(String::new());
    let engine_pack_version = RwSignal::new(Option::<String>::None);
    let engine_pack_busy = RwSignal::new(false);
    let engine_pack_status = RwSignal::new(String::new());
    spawn_local(async move {
        calibration.set(bridge::get_calibration().await);
        let prefs = bridge::get_preferences().await;
        apply_theme(&prefs.theme);
        preferences.set(prefs);
        engine_pack_version.set(bridge::engine_pack_version().await);
    });

    let reset_generated_audio = move || {
        segment_states.update(|list| {
            for item in list.iter_mut() {
                item.audio_b64 = None;
                item.duration = 0.0;
                item.status = SegmentStatus::Idle;
            }
        });
    };

    // Estado real del motor cuando corremos dentro de Tauri; mock en el navegador.
    Effect::new(move |_| {
        spawn_local(async move {
            if let Some(real) = bridge::engine_status().await {
                status.set(real);
            }
            metrics.set(bridge::system_metrics().await);
        });
    });

    let status_poll = Interval::new(1200, move || {
        spawn_local(async move {
            if let Some(real) = bridge::engine_status().await {
                status.set(real);
            }
            metrics.set(bridge::system_metrics().await);
        });
    });
    status_poll.forget();

    // Ajustes, términos y modelo.
    Effect::new(move |_| {
        spawn_local(async move {
            let state = bridge::app_state().await;
            app_state.set(Some(state));
            loaded.set(true);
        });
    });

    // Voces guardadas.
    Effect::new(move |_| {
        spawn_local(async move {
            let list = bridge::list_voices().await;
            let selected = selected_voice.get_untracked();
            let still_exists = selected
                .as_ref()
                .map(|id| list.iter().any(|voice| &voice.id == id))
                .unwrap_or(false);
            if !still_exists {
                selected_voice.set(list.first().map(|voice| voice.id.clone()));
            }
            voices.set(list);
        });
    });

    // Historial de audios finales.
    Effect::new(move |_| {
        spawn_local(async move {
            history_entries.set(bridge::list_history().await);
        });
    });

    // Proyectos: se recargan al entrar en la sección.
    Effect::new(move |_| {
        if section.get() == Section::Projects {
            spawn_local(async move {
                projects.set(bridge::list_projects().await);
            });
        }
    });

    // Progreso de la descarga del modelo ASR.
    let asr_poll = Interval::new(700, move || {
        if asr_busy.get_untracked() {
            spawn_local(async move {
                if let Some(progress) = bridge::download_progress().await {
                    asr_progress.set(progress);
                }
            });
        }
    });
    asr_poll.forget();

    // Los segmentos siguen al texto del editor; si el texto cambia, el audio
    // generado deja de ser válido.
    Effect::new(move |_| {
        let value = text.get();
        if skip_text_sync.get_untracked().as_deref() == Some(value.as_str()) {
            skip_text_sync.set(None);
            return;
        }
        let states = split_segments(&value)
            .into_iter()
            .map(SegmentState::new)
            .collect();
        segment_states.set(states);
    });

    let onboarding_visible = move || {
        app_state
            .get()
            .map(|state| !state.onboarding_completed)
            .unwrap_or(false)
    };
    let shell_visible = move || loaded.get() && !onboarding_visible();

    let reopen_onboarding = move |_| {
        settings_open.set(false);
        spawn_local(async move {
            if let Ok(state) = bridge::reset_onboarding().await {
                app_state.set(Some(state));
            }
        });
    };
    let open_models_dir = move |_| {
        spawn_local(async move {
            let _ = bridge::open_models_dir().await;
        });
    };
    let delete_model_action = move |_| {
        spawn_local(async move {
            if let Ok(state) = bridge::delete_model().await {
                app_state.set(Some(state));
            }
        });
    };
    let install_asr_action = move |_| {
        if asr_busy.get() {
            return;
        }
        asr_busy.set(true);
        asr_progress.set(DownloadProgress::default());
        ui_message.set("Descargando modelo de transcripción…".to_string());
        spawn_local(async move {
            match bridge::download_asr().await {
                Ok(state) => {
                    app_state.set(Some(state));
                    ui_message.set("Transcripción automática instalada (offline).".to_string());
                }
                Err(err) => ui_message.set(format!("No pude instalar ASR: {err}")),
            }
            asr_busy.set(false);
        });
    };
    let use_cached_asr_action = move |_| {
        spawn_local(async move {
            match bridge::use_cached_asr().await {
                Ok(state) => {
                    app_state.set(Some(state));
                    ui_message.set("ASR del caché activado (offline).".to_string());
                }
                Err(err) => ui_message.set(format!("No pude activar el ASR: {err}")),
            }
        });
    };
    let delete_asr_action = move |_| {
        spawn_local(async move {
            match bridge::delete_asr().await {
                Ok(state) => {
                    app_state.set(Some(state));
                    ui_message.set("Modelo ASR eliminado.".to_string());
                }
                Err(err) => ui_message.set(format!("No pude eliminar el ASR: {err}")),
            }
        });
    };
    let asr_model = move || {
        app_state
            .get()
            .and_then(|state| state.models.into_iter().find(|model| model.id == ASR_ID))
    };
    let asr_ready = move || asr_model().map(|model| model.is_ready()).unwrap_or(false);
    let asr_installed = move || {
        asr_model()
            .map(|model| model.state == ModelState::Installed)
            .unwrap_or(false)
    };
    let restart_engine_action = move |_| {
        spawn_local(async move {
            if let Some(engine_status) = bridge::restart_engine().await {
                status.set(engine_status);
            }
        });
    };
    let show_engine_logs = move |_| {
        spawn_local(async move {
            if let Some(logs) = bridge::engine_logs().await {
                engine_logs_text.set(logs);
            }
        });
    };
    let test_engine_action = move |_| {
        settings_open.set(false);
        busy.set(true);
        ui_message.set("Probando el motor MLX…".to_string());
        let request = SynthRequest {
            text: "Hola, el motor MLX de Lukuma funciona.".to_string(),
            language: "es".to_string(),
            num_steps: 8,
            guidance_scale: 2.0,
            instruct: None,
            ref_audio: None,
            ref_text: None,
            duration_s: None,
        };
        spawn_local(async move {
            match bridge::synthesize(request, None).await {
                Ok(result) => {
                    diagnostic_audio
                        .set(Some(format!("data:audio/wav;base64,{}", result.audio_b64)));
                    ui_message.set(format!(
                        "Prueba del motor lista · {:.1} s · {} pasos",
                        result.duration, result.num_steps
                    ));
                }
                Err(err) => ui_message.set(format!("Error del motor: {err}")),
            }
            busy.set(false);
        });
    };

    let change_theme_action = move |theme: String| {
        apply_theme(&theme);
        preferences.update(|prefs| prefs.theme = theme.clone());
        spawn_local(async move {
            match bridge::update_preferences(None, Some(theme)).await {
                Ok(prefs) => {
                    apply_theme(&prefs.theme);
                    preferences.set(prefs);
                }
                Err(err) => ui_message.set(format!("No pude guardar el tema: {err}")),
            }
        });
    };
    let choose_export_dir_action = move |_| {
        spawn_local(async move {
            match bridge::pick_folder("Elige la carpeta de exportación".to_string()).await {
                Ok(Some(path)) => match bridge::update_preferences(Some(path), None).await {
                    Ok(prefs) => {
                        preferences.set(prefs);
                        ui_message.set("Carpeta de exportación actualizada.".to_string());
                    }
                    Err(err) => ui_message.set(format!("No pude guardar la carpeta: {err}")),
                },
                Ok(None) => {}
                Err(err) => ui_message.set(err),
            }
        });
    };
    let reset_export_dir_action = move |_| {
        spawn_local(async move {
            match bridge::update_preferences(Some(String::new()), None).await {
                Ok(prefs) => {
                    preferences.set(prefs);
                    ui_message.set("Exportación de vuelta en Descargas.".to_string());
                }
                Err(err) => ui_message.set(format!("No pude guardar la carpeta: {err}")),
            }
        });
    };
    let open_logs_action = move |_| {
        spawn_local(async move {
            if let Err(err) = bridge::open_logs_dir().await {
                ui_message.set(format!("No pude abrir los logs: {err}"));
            }
        });
    };
    let import_pack_action = move |kind: &'static str| {
        move |_| {
            if pack_busy.get() {
                return;
            }
            spawn_local(async move {
                let label = if kind == "asr" { "ASR" } else { "OmniVoice" };
                match bridge::pick_folder(format!("Elige la carpeta del pack {label}")).await {
                    Ok(Some(source)) => {
                        pack_busy.set(true);
                        pack_status.set("Importando pack…".to_string());
                        match bridge::import_model_pack(kind.to_string(), source).await {
                            Ok(state) => {
                                app_state.set(Some(state));
                                pack_status.set(
                                    "Pack importado. El motor se reinició con el nuevo pack."
                                        .to_string(),
                                );
                            }
                            Err(err) => {
                                pack_status.set(format!("No pude importar el pack: {err}"));
                            }
                        }
                        pack_busy.set(false);
                    }
                    Ok(None) => {}
                    Err(err) => pack_status.set(err),
                }
            });
        }
    };
    let import_tts_pack_action = import_pack_action("tts");
    let import_asr_pack_action = import_pack_action("asr");
    let update_engine_pack_action = move |_| {
        if engine_pack_busy.get() || busy.get() {
            return;
        }
        spawn_local(async move {
            match bridge::pick_folder(
                "Elige el engine pack (debe contener bin/python y server.py)".to_string(),
            )
            .await
            {
                Ok(Some(source)) => {
                    engine_pack_busy.set(true);
                    engine_pack_status.set("Actualizando engine pack…".to_string());
                    match bridge::import_engine_pack(source).await {
                        Ok(engine_status) => {
                            status.set(engine_status);
                            engine_pack_version.set(bridge::engine_pack_version().await);
                            engine_pack_status
                                .set("Engine pack actualizado y motor reiniciado.".to_string());
                        }
                        Err(err) => {
                            engine_pack_status.set(format!("No pude actualizar el engine: {err}"));
                        }
                    }
                    engine_pack_busy.set(false);
                }
                Ok(None) => {}
                Err(err) => engine_pack_status.set(err),
            }
        });
    };

    let selected_history = move || {
        let id = history_selected.get();
        history_entries
            .get()
            .into_iter()
            .find(|entry| Some(entry.id.clone()) == id)
    };
    let refresh_history = move || {
        spawn_local(async move {
            history_entries.set(bridge::list_history().await);
        });
    };
    let play_history = move |id: String| {
        history_selected.set(Some(id.clone()));
        history_audio_src.set(None);
        spawn_local(async move {
            match bridge::history_audio(id).await {
                Ok(audio) => history_audio_src.set(Some(format!("data:audio/wav;base64,{audio}"))),
                Err(err) => ui_message.set(err),
            }
        });
    };
    let voice_history_entries = move || {
        let voice_id = selected_voice.get();
        history_entries
            .get()
            .into_iter()
            .filter(|entry| entry.voice_id == voice_id)
            .collect::<Vec<_>>()
    };
    let selected_voice_history = move || {
        let id = voice_history_selected.get();
        history_entries
            .get()
            .into_iter()
            .find(|entry| Some(entry.id.clone()) == id)
    };
    let play_voice_history = move |entry: HistoryEntry| {
        voice_history_selected.set(Some(entry.id.clone()));
        history_selected.set(Some(entry.id.clone()));
        voice_history_audio.set(None);
        history_audio_src.set(None);
        spawn_local(async move {
            match bridge::history_audio(entry.id).await {
                Ok(audio) => {
                    let src = format!("data:audio/wav;base64,{audio}");
                    voice_history_audio.set(Some(src.clone()));
                    history_audio_src.set(Some(src));
                }
                Err(err) => ui_message.set(err),
            }
        });
    };
    let refresh_projects = move || {
        spawn_local(async move {
            projects.set(bridge::list_projects().await);
        });
    };
    let apply_project = move |data: ProjectData| {
        let Some(first_lane) = data.project.lanes.first().map(|lane| lane.id.clone()) else {
            return;
        };
        let current = active_lane.get_untracked();
        if !data.project.lanes.iter().any(|lane| lane.id == current) {
            active_lane.set(first_lane);
        }
        project_media_audio.set(None);
        project_media_playing.set(None);
        selected_entry.set(None);
        clip_drag.set(None);
        preview_src.set(None);
        preview_playing.set(false);
        project_notice.set(String::new());
        playhead.set(playhead.get_untracked().min(data.project.duration.max(0.0)));
        open_project.set(Some(data));
    };
    let open_project_action = move |path: String| {
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::open_project(path).await {
                Ok(data) => {
                    apply_project(data);
                    section.set(Section::Projects);
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let create_project_action = move |_| {
        let name = new_project_name.get().trim().to_string();
        if name.is_empty() {
            project_error.set("Ponle un nombre al proyecto.".to_string());
            return;
        }
        let context = new_project_context.get();
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::create_project(name, context).await {
                Ok(data) => {
                    new_project_open.set(false);
                    new_project_name.set(String::new());
                    new_project_context.set(String::new());
                    apply_project(data);
                    refresh_projects();
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let arm_project_delete = move |summary: ProjectSummary| {
        project_delete_target.set(Some(summary));
    };
    let confirm_delete_project = move |_| {
        let Some(target) = project_delete_target.get() else {
            return;
        };
        project_delete_target.set(None);
        project_busy.set(true);
        spawn_local(async move {
            match bridge::delete_project(target.path.clone()).await {
                Ok(()) => {
                    if open_project
                        .get_untracked()
                        .map(|data| data.path == target.path)
                        .unwrap_or(false)
                    {
                        open_project.set(None);
                    }
                    refresh_projects();
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let add_lane_action = move |_| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        spawn_local(async move {
            match bridge::add_project_lane(data.path, String::new()).await {
                Ok(data) => {
                    let new_lane = data.project.lanes.last().map(|lane| lane.id.clone());
                    apply_project(data);
                    if let Some(lane) = new_lane {
                        active_lane.set(lane);
                    }
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let toggle_lane_mute = move |lane_id: String, mute: bool| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match bridge::update_project_lane(data.path, lane_id, None, None, Some(mute)).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
        });
    };
    let set_lane_gain = move |lane_id: String, gain: f32| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match bridge::update_project_lane(data.path, lane_id, None, Some(gain), None).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
        });
    };
    let delete_lane_action = move |lane_id: String| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        spawn_local(async move {
            match bridge::delete_project_lane(data.path, lane_id).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let play_project_media = move |clip_id: String| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        let label = data
            .project
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .and_then(|clip| clip.name.clone())
            .unwrap_or_else(|| clip_id.clone());
        spawn_local(async move {
            match bridge::project_audio(data.path, clip_id).await {
                Ok(audio) => {
                    project_media_audio.set(Some(format!("data:audio/wav;base64,{audio}")));
                    project_media_playing.set(Some(label));
                }
                Err(err) => project_error.set(err),
            }
        });
    };
    let add_media_action = move |clip_id: String| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        let lane = active_lane.get_untracked();
        project_busy.set(true);
        spawn_local(async move {
            match bridge::add_media_to_lane(data.path, clip_id, lane).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let arm_media_delete = move |clip_id: String, label: String| {
        media_delete_target.set(Some((clip_id, label)));
    };
    let confirm_remove_media = move |_| {
        let Some((clip_id, _)) = media_delete_target.get() else {
            return;
        };
        media_delete_target.set(None);
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        spawn_local(async move {
            match bridge::remove_project_media(data.path, clip_id).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let update_entry_action = move |index: usize,
                                    in_point: Option<f64>,
                                    out_point: Option<f64>,
                                    lane_id: Option<String>,
                                    gain: Option<f32>,
                                    fade_in: Option<f32>,
                                    fade_out: Option<f32>| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::update_project_entry(
                data.path, index, in_point, out_point, lane_id, gain, fade_in, fade_out,
            )
            .await
            {
                Ok(data) => {
                    apply_project(data);
                    selected_entry.set(Some(index));
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let split_entry_action = move |index: usize, at: f64| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::split_project_entry(data.path, index, at).await {
                Ok(data) => {
                    let new_index = (index + 1).min(data.project.entries.len().saturating_sub(1));
                    apply_project(data);
                    selected_entry.set(Some(new_index));
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let remove_entry_action = move |index: usize| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::remove_project_entry(data.path, index).await {
                Ok(data) => apply_project(data),
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let export_project_action = move |_| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        project_notice.set(String::new());
        spawn_local(async move {
            match bridge::export_project_mix(data.path).await {
                Ok(path) => project_notice.set(format!("WAV exportado en {path}")),
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let project_generate_action = move |_| {
        if project_gen_busy.get() {
            return;
        }
        let text_value = project_gen_text.get().trim().to_string();
        if text_value.is_empty() {
            project_gen_error.set("Escribe el texto que quieres generar.".to_string());
            return;
        }
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        let profile = project_gen_voice.get_untracked().and_then(|id| {
            voices
                .get_untracked()
                .into_iter()
                .find(|voice| voice.id == id)
        });
        let designed = profile
            .as_ref()
            .map(VoiceProfile::is_designed)
            .unwrap_or(false);
        let request = SynthRequest {
            text: text_value,
            language: project_gen_language.get_untracked(),
            num_steps: (project_gen_steps.get_untracked().round() as u32).clamp(4, 64),
            guidance_scale: project_gen_guidance.get_untracked() as f32,
            instruct: if designed {
                profile.as_ref().and_then(|voice| voice.instruct.clone())
            } else {
                None
            },
            ref_audio: if designed {
                None
            } else {
                profile.as_ref().and_then(|voice| voice.path.clone())
            },
            ref_text: if designed {
                None
            } else {
                profile.as_ref().and_then(|voice| {
                    (!voice.ref_text.trim().is_empty()).then(|| voice.ref_text.clone())
                })
            },
            duration_s: None,
        };
        let meta = SynthMeta {
            voice_name: Some(
                profile
                    .as_ref()
                    .map(|voice| voice.name.clone())
                    .unwrap_or_else(|| "Voz automática".to_string()),
            ),
            voice_id: profile.as_ref().map(|voice| voice.id.clone()),
            mode: Some(if designed { "design" } else { "create" }.to_string()),
            batch_id: Some(format!("p{}", js_sys::Date::now() as u64)),
        };
        project_gen_busy.set(true);
        project_gen_error.set(String::new());
        spawn_local(async move {
            match bridge::generate_project_audio(data.path, request, meta).await {
                Ok(data) => {
                    apply_project(data);
                    project_generate_open.set(false);
                    project_gen_text.set(String::new());
                    project_notice
                        .set("Audio generado y guardado solo en este proyecto.".to_string());
                }
                Err(err) => project_gen_error.set(err),
            }
            project_gen_busy.set(false);
        });
    };
    let preview_action = move |_| {
        if preview_busy.get_untracked() {
            return;
        }
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        if preview_src.get_untracked().is_none() {
            preview_busy.set(true);
            project_error.set(String::new());
            spawn_local(async move {
                match bridge::preview_project(data.path).await {
                    Ok(audio) => {
                        preview_src.set(Some(format!("data:audio/wav;base64,{audio}")));
                    }
                    Err(err) => project_error.set(err),
                }
                preview_busy.set(false);
            });
            return;
        }
        let Some(audio) = preview_audio.get() else {
            return;
        };
        if preview_playing.get_untracked() {
            let _ = audio.pause();
            preview_playing.set(false);
        } else {
            if audio.current_time() >= audio.duration() - 0.05 {
                audio.set_current_time(0.0);
                playhead.set(0.0);
            }
            let _ = audio.play();
            preview_playing.set(true);
        }
    };
    Effect::new(move |_| {
        if preview_src.get().is_some() {
            if let Some(audio) = preview_audio.get() {
                let start = playhead.get_untracked();
                if start > 0.0 {
                    audio.set_current_time(start.min((audio.duration() - 0.01).max(0.0)));
                }
                let _ = audio.play();
            } else {
                let node = preview_audio;
                Timeout::new(60, move || {
                    if let Some(audio) = node.get() {
                        let start = playhead.get_untracked();
                        if start > 0.0 {
                            audio.set_current_time(start.min((audio.duration() - 0.01).max(0.0)));
                        }
                        let _ = audio.play();
                    }
                })
                .forget();
            }
        }
    });

    let handle_project_file = move |ev: web_sys::Event| {
        let Some(input) = ev
            .target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        input.set_value("");
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::read_audio_file(file).await {
                Ok(audio) => {
                    match bridge::import_project_audio(data.path, audio.filename, audio.audio_b64)
                        .await
                    {
                        Ok(data) => apply_project(data),
                        Err(err) => project_error.set(err),
                    }
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };
    let add_history_project_action = move |history_id: String| {
        let Some(data) = open_project.get_untracked() else {
            return;
        };
        project_busy.set(true);
        project_error.set(String::new());
        spawn_local(async move {
            match bridge::add_history_to_project(data.path, history_id).await {
                Ok(data) => {
                    apply_project(data);
                    project_history_picker_open.set(false);
                }
                Err(err) => project_error.set(err),
            }
            project_busy.set(false);
        });
    };

    let reuse_history = move |_| {
        let Some(entry) = selected_history() else {
            return;
        };
        language.set(entry.language.clone());
        steps.set((entry.num_steps.max(4) as f64).min(64.0));
        guidance.set(entry.guidance_scale as f64);
        text.set(entry.text);
        let mut missing = false;
        if let Some(id) = entry.voice_id {
            if voices.get_untracked().iter().any(|voice| voice.id == id) {
                selected_voice.set(Some(id));
            } else {
                selected_voice.set(None);
                missing = true;
            }
        } else {
            selected_voice.set(None);
        }
        voice_sample_src.set(None);
        ui_message.set(if missing {
            "La voz original ya no existe; se usará voz automática.".to_string()
        } else {
            "Texto y parámetros cargados desde el historial.".to_string()
        });
    };
    let reveal_history_action = move |_| {
        let Some(entry) = selected_history() else {
            return;
        };
        spawn_local(async move {
            if let Err(err) = bridge::reveal_history(entry.id).await {
                ui_message.set(err);
            }
        });
    };
    let open_history_dir_action = move |_| {
        spawn_local(async move {
            if let Err(err) = bridge::open_history_dir().await {
                ui_message.set(err);
            }
        });
    };
    let arm_delete_history = move |entry: HistoryEntry| {
        history_delete_target.set(Some(entry));
    };
    let confirm_delete_history = move |_| {
        let Some(entry) = history_delete_target.get() else {
            return;
        };
        history_delete_target.set(None);
        let is_selected = history_selected.get_untracked().as_deref() == Some(entry.id.as_str());
        let is_voice_selected =
            voice_history_selected.get_untracked().as_deref() == Some(entry.id.as_str());
        spawn_local(async move {
            match bridge::delete_history(entry.id.clone()).await {
                Ok(entries) => {
                    if is_selected {
                        history_selected.set(None);
                        history_audio_src.set(None);
                    }
                    if is_voice_selected {
                        voice_history_selected.set(None);
                        voice_history_audio.set(None);
                    }
                    history_entries.set(entries);
                    ui_message.set("Audio eliminado del historial.".to_string());
                }
                Err(err) => ui_message.set(format!("No pude eliminar el audio: {err}")),
            }
        });
    };

    let selected_profile = move || {
        let id = selected_voice.get();
        voices
            .get()
            .into_iter()
            .find(|voice| Some(voice.id.clone()) == id)
    };
    let voice_title = move || {
        selected_profile()
            .map(|voice| voice.name)
            .unwrap_or_else(|| "Voz automática".to_string())
    };
    let voice_subtitle = move || {
        selected_profile()
            .map(|voice| {
                if voice.is_designed() {
                    format!(
                        "{} · diseñada · {}",
                        voice.language,
                        voice.preset.as_deref().unwrap_or("sin preset")
                    )
                } else {
                    format!("{} · {:.0} s · clonada", voice.language, voice.duration)
                }
            })
            .unwrap_or_else(|| "Sin referencia · el modelo elige la voz".to_string())
    };

    let reset_voice_form = move || {
        voice_draft_kind.set(None);
        voice_name.set(String::new());
        voice_language.set("es".to_string());
        voice_ref_text.set(String::new());
        voice_consent.set(false);
        voice_audio_input.set(None);
        voice_preset.set("Mujer joven".to_string());
        voice_instruct.set("female, young adult".to_string());
        voice_error.set(String::new());
    };

    let open_voice_modal = move |_| {
        reset_voice_form();
        voice_modal_open.set(true);
    };
    let close_voice_modal = move |_| {
        if voice_recording.get_untracked() {
            bridge::cancel_recording();
        }
        voice_recording.set(false);
        voice_modal_open.set(false);
    };

    let handle_voice_file = move |ev: web_sys::Event| {
        let Some(input) = ev
            .target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        input.set_value("");
        voice_error.set(String::new());
        spawn_local(async move {
            match bridge::read_audio_file(file).await {
                Ok(audio) => voice_audio_input.set(Some(audio)),
                Err(err) => voice_error.set(err),
            }
        });
    };

    let toggle_recording = move |_| {
        if voice_recording.get() {
            voice_recording.set(false);
            spawn_local(async move {
                match bridge::stop_recording().await {
                    Ok(audio) => voice_audio_input.set(Some(audio)),
                    Err(err) => voice_error.set(format!("No pude procesar la grabación: {err}")),
                }
            });
        } else {
            voice_error.set(String::new());
            voice_recording.set(true);
            spawn_local(async move {
                if let Err(err) = bridge::start_recording().await {
                    voice_recording.set(false);
                    voice_error.set(err);
                }
            });
        }
    };

    let save_voice = move |_| {
        if voice_busy.get() {
            return;
        }
        let name = voice_name.get().trim().to_string();
        if name.is_empty() {
            voice_error.set("Ponle un nombre a la voz.".to_string());
            return;
        }
        let Some(audio) = voice_audio_input.get() else {
            voice_error.set("Graba o importa un audio de referencia.".to_string());
            return;
        };
        if !voice_consent.get() {
            voice_error.set("Confirma que tienes permiso para clonar esta voz.".to_string());
            return;
        }
        voice_busy.set(true);
        voice_error.set(String::new());
        let request = CreateVoiceRequest {
            audio_b64: audio.audio_b64,
            filename: audio.filename,
            name,
            language: voice_language.get(),
            ref_text: voice_ref_text.get().trim().to_string(),
            consent: true,
        };
        spawn_local(async move {
            match bridge::create_voice(request).await {
                Ok(profile) => {
                    selected_voice.set(Some(profile.id.clone()));
                    reset_generated_audio();
                    voices.update(|list| {
                        list.retain(|voice| voice.id != profile.id);
                        list.insert(0, profile.clone());
                    });
                    reset_voice_form();
                    voice_modal_open.set(false);
                    voice_sample_src.set(None);
                    ui_message.set(format!(
                        "Voz «{}» creada y lista para clonar.",
                        profile.name
                    ));
                }
                Err(err) => voice_error.set(err),
            }
            voice_busy.set(false);
        });
    };

    let save_designed_voice = move |_| {
        if voice_busy.get() {
            return;
        }
        let name = voice_name.get().trim().to_string();
        if name.is_empty() {
            voice_error.set("Ponle un nombre a la voz.".to_string());
            return;
        }
        let instruct = voice_instruct.get().trim().to_string();
        if instruct.is_empty() {
            voice_error.set("Describe cómo suena la voz diseñada.".to_string());
            return;
        }
        voice_busy.set(true);
        voice_error.set(String::new());
        let request = CreateDesignedVoiceRequest {
            name,
            language: voice_language.get(),
            preset: voice_preset.get(),
            instruct,
        };
        spawn_local(async move {
            match bridge::create_designed_voice(request).await {
                Ok(profile) => {
                    selected_voice.set(Some(profile.id.clone()));
                    reset_generated_audio();
                    voices.update(|list| {
                        list.retain(|voice| voice.id != profile.id);
                        list.insert(0, profile.clone());
                    });
                    reset_voice_form();
                    voice_modal_open.set(false);
                    voice_sample_src.set(None);
                    ui_message.set(format!(
                        "Voz diseñada «{}» creada y lista para usar.",
                        profile.name
                    ));
                }
                Err(err) => voice_error.set(err),
            }
            voice_busy.set(false);
        });
    };

    let save_new_voice = move |_| match voice_draft_kind.get() {
        Some(VoiceKind::Designed) => save_designed_voice(()),
        Some(VoiceKind::Cloned) => save_voice(()),
        None => voice_error.set("Elige clonar o diseñar la voz.".to_string()),
    };

    let arm_delete_voice = move |id: String| {
        if let Some(profile) = voices
            .get_untracked()
            .into_iter()
            .find(|voice| voice.id == id)
        {
            delete_target.set(Some(profile));
        }
    };

    let confirm_delete_voice = move |_| {
        let Some(profile) = delete_target.get() else {
            return;
        };
        delete_target.set(None);
        spawn_local(async move {
            match bridge::delete_voice(profile.id.clone()).await {
                Ok(list) => {
                    if selected_voice.get_untracked().as_deref() == Some(profile.id.as_str()) {
                        selected_voice.set(list.first().map(|voice| voice.id.clone()));
                        reset_generated_audio();
                    }
                    voices.set(list);
                    voice_sample_src.set(None);
                    ui_message.set(format!("Voz «{}» eliminada.", profile.name));
                }
                Err(err) => ui_message.set(format!("No pude eliminar la voz: {err}")),
            }
        });
    };

    let play_sample = move |_| {
        let Some(profile) = selected_profile() else {
            ui_message.set("Selecciona una voz guardada para escuchar su muestra.".to_string());
            return;
        };
        if profile.is_designed() {
            ui_message.set("Las voces diseñadas no tienen audio de referencia.".to_string());
            return;
        }
        spawn_local(async move {
            match bridge::voice_audio(profile.id.clone()).await {
                Ok(audio) => voice_sample_src.set(Some(format!("data:audio/wav;base64,{audio}"))),
                Err(err) => ui_message.set(err),
            }
        });
    };

    let status_class = move || match status.get().state {
        EngineState::Stopped => "status-pill stopped",
        EngineState::Starting => "status-pill warn",
        EngineState::Ready => "status-pill ok",
        EngineState::Generating => "status-pill busy",
        EngineState::Error => "status-pill err",
    };
    let status_label = move || match status.get().state {
        EngineState::Stopped => "Motor detenido",
        EngineState::Starting => "Cargando motor…",
        EngineState::Ready => "Motor listo",
        EngineState::Generating => "Generando…",
        EngineState::Error => "Error del motor",
    };

    let char_count = move || format!("{} caracteres", text.get().chars().count());
    let eta = move || {
        let calibration = calibration.get();
        let segments = segment_states.get();
        let estimate = if segments.is_empty() {
            calibration.estimate_seconds(&text.get(), steps.get())
        } else {
            let total = segments
                .iter()
                .filter_map(|segment| calibration.estimate_seconds(&segment.text, steps.get()))
                .sum::<f64>();
            (total > 0.0).then_some(total)
        };
        estimate
            .map(|seconds| format!("ETA ~{seconds:.1} s"))
            .unwrap_or_else(|| "ETA —".to_string())
    };
    let calibrate_eta_action = move |_| {
        if calibration_busy.get() || busy.get() {
            return;
        }
        calibration_busy.set(true);
        calibration_status.set("Calibrando con el motor real…".to_string());
        ui_message.set("Calibrando ETA con el motor real…".to_string());
        spawn_local(async move {
            match bridge::calibrate_eta().await {
                Ok(calibration_value) => {
                    let samples = calibration_value.samples;
                    calibration.set(calibration_value.clone());
                    calibration_status.set(format!(
                        "RTF {:.2}× · {} medida{}",
                        calibration_value.rtf,
                        samples,
                        if samples == 1 { "" } else { "s" }
                    ));
                    ui_message.set(format!(
                        "ETA calibrada: RTF {:.2}× con {} medida{}.",
                        calibration_value.rtf,
                        samples,
                        if samples == 1 { "" } else { "s" }
                    ));
                }
                Err(err) => {
                    calibration_status.set(format!("No pude calibrar: {err}"));
                    ui_message.set(format!("No pude calibrar el ETA: {err}"));
                }
            }
            calibration_busy.set(false);
        });
    };

    let generate = move || {
        if busy.get() || calibration_busy.get() {
            return;
        }
        let states = segment_states.get_untracked();
        if states.is_empty() {
            return;
        }
        busy.set(true);
        let profile = selected_profile();
        let designed = profile
            .as_ref()
            .map(VoiceProfile::is_designed)
            .unwrap_or(false);
        let reference = match profile.as_ref() {
            Some(voice) if voice.is_designed() => format!("voz diseñada «{}»", voice.name),
            Some(voice) => format!("voz «{}»", voice.name),
            None => "voz automática".to_string(),
        };
        let meta = SynthMeta {
            voice_name: Some(
                profile
                    .as_ref()
                    .map(|voice| voice.name.clone())
                    .unwrap_or_else(|| "Voz automática".to_string()),
            ),
            voice_id: profile.as_ref().map(|voice| voice.id.clone()),
            mode: Some(if designed { "design" } else { "create" }.to_string()),
            batch_id: Some(format!("b{}", js_sys::Date::now() as u64)),
        };
        let language_value = language.get();
        let step_count = (steps.get().round() as u32).clamp(4, 64);
        let guidance_value = guidance.get() as f32;
        let ref_audio = if designed {
            None
        } else {
            profile.as_ref().and_then(|voice| voice.path.clone())
        };
        let ref_text = if designed {
            None
        } else {
            profile.as_ref().and_then(|voice| {
                (!voice.ref_text.trim().is_empty()).then(|| voice.ref_text.clone())
            })
        };
        let instruct = if designed {
            profile.as_ref().and_then(|voice| voice.instruct.clone())
        } else {
            None
        };
        let total = states.len();
        let calibration_now = calibration.get_untracked();
        let estimates = states
            .iter()
            .map(|state| {
                calibration_now
                    .estimate_seconds(&state.text, step_count as f64)
                    .unwrap_or(1.5)
            })
            .collect::<Vec<_>>();
        let total_estimate = estimates.iter().sum::<f64>().max(0.5);
        let started_ms = js_sys::Date::now();
        let mut completed_estimate = 0.0f64;
        gen_progress.set(Some(GenerationProgress {
            done: 0,
            total,
            percent: 0.0,
            remaining: total_estimate,
        }));
        segment_states.update(|list| {
            for item in list.iter_mut() {
                item.audio_b64 = None;
                item.duration = 0.0;
                item.status = SegmentStatus::Idle;
            }
        });
        ui_message.set(format!(
            "Generando {total} segmento{} con {reference} · ETA ~{total_estimate:.0} s…",
            if total == 1 { "" } else { "s" }
        ));
        spawn_local(async move {
            for (index, state) in states.iter().enumerate() {
                let elapsed = (js_sys::Date::now() - started_ms) / 1000.0;
                let pace = if completed_estimate > 0.1 {
                    (elapsed / completed_estimate).clamp(0.3, 4.0)
                } else {
                    1.0
                };
                let remaining = (total_estimate - completed_estimate).max(0.0) * pace;
                gen_progress.set(Some(GenerationProgress {
                    done: index,
                    total,
                    percent: (completed_estimate / total_estimate * 100.0).clamp(0.0, 100.0),
                    remaining,
                }));
                segment_states.update(|list| {
                    if let Some(item) = list.get_mut(index) {
                        item.status = SegmentStatus::Generating;
                    }
                });
                ui_message.set(format!(
                    "Generando segmento {}/{} · quedan ~{remaining:.0} s…",
                    index + 1,
                    total
                ));
                let request = SynthRequest {
                    text: state.text.clone(),
                    language: language_value.clone(),
                    num_steps: step_count,
                    guidance_scale: guidance_value,
                    instruct: instruct.clone(),
                    ref_audio: ref_audio.clone(),
                    ref_text: ref_text.clone(),
                    duration_s: None,
                };
                match bridge::synthesize(request, Some(meta.clone())).await {
                    Ok(result) => {
                        let audio = result.audio_b64;
                        segment_states.update(|list| {
                            if let Some(item) = list.get_mut(index) {
                                item.audio_b64 = Some(audio);
                                item.duration = result.duration as f64;
                                item.status = SegmentStatus::Ready;
                            }
                        });
                        completed_estimate += estimates.get(index).copied().unwrap_or(0.0);
                        calibration.set(bridge::get_calibration().await);
                        gen_progress.set(Some(GenerationProgress {
                            done: index + 1,
                            total,
                            percent: (completed_estimate / total_estimate * 100.0)
                                .clamp(0.0, 100.0),
                            remaining: (total_estimate - completed_estimate).max(0.0),
                        }));
                    }
                    Err(err) => {
                        segment_states.update(|list| {
                            if let Some(item) = list.get_mut(index) {
                                item.status = SegmentStatus::Error;
                            }
                        });
                        ui_message.set(format!("Error en el segmento {}: {err}", index + 1));
                        gen_progress.set(None);
                        refresh_history();
                        busy.set(false);
                        return;
                    }
                }
            }
            gen_progress.set(None);
            refresh_history();
            ui_message.set(format!(
                "{total} segmento{} guardado{} en el historial de {reference}.",
                if total == 1 { "" } else { "s" },
                if total == 1 { "" } else { "s" },
            ));
            busy.set(false);
        });
    };

    let regenerate_segment = move |index: usize| {
        if busy.get() || calibration_busy.get() {
            return;
        }
        let Some(state) = segment_states.get_untracked().get(index).cloned() else {
            return;
        };
        let profile = selected_profile();
        let designed = profile
            .as_ref()
            .map(VoiceProfile::is_designed)
            .unwrap_or(false);
        let request = SynthRequest {
            text: state.text,
            language: language.get(),
            num_steps: (steps.get().round() as u32).clamp(4, 64),
            guidance_scale: guidance.get() as f32,
            instruct: if designed {
                profile.as_ref().and_then(|voice| voice.instruct.clone())
            } else {
                None
            },
            ref_audio: if designed {
                None
            } else {
                profile.as_ref().and_then(|voice| voice.path.clone())
            },
            ref_text: if designed {
                None
            } else {
                profile.as_ref().and_then(|voice| {
                    (!voice.ref_text.trim().is_empty()).then(|| voice.ref_text.clone())
                })
            },
            duration_s: None,
        };
        let meta = SynthMeta {
            voice_name: Some(
                profile
                    .as_ref()
                    .map(|voice| voice.name.clone())
                    .unwrap_or_else(|| "Voz automática".to_string()),
            ),
            voice_id: profile.as_ref().map(|voice| voice.id.clone()),
            mode: Some(if designed { "design" } else { "create" }.to_string()),
            batch_id: Some(format!("b{}", js_sys::Date::now() as u64)),
        };
        busy.set(true);
        segment_states.update(|list| {
            if let Some(item) = list.get_mut(index) {
                item.status = SegmentStatus::Generating;
            }
        });
        ui_message.set(format!("Regenerando segmento {}…", index + 1));
        spawn_local(async move {
            match bridge::synthesize(request, Some(meta)).await {
                Ok(result) => {
                    let audio = result.audio_b64;
                    segment_states.update(|list| {
                        if let Some(item) = list.get_mut(index) {
                            item.audio_b64 = Some(audio);
                            item.duration = result.duration as f64;
                            item.status = SegmentStatus::Ready;
                        }
                    });
                    refresh_history();
                    ui_message.set(format!(
                        "Segmento {} regenerado y guardado · {:.1} s.",
                        index + 1,
                        result.duration
                    ));
                }
                Err(err) => {
                    segment_states.update(|list| {
                        if let Some(item) = list.get_mut(index) {
                            item.status = SegmentStatus::Error;
                        }
                    });
                    ui_message.set(format!("Error en el segmento {}: {err}", index + 1));
                }
            }
            busy.set(false);
        });
    };

    let move_segment = move |index: usize, delta: i32| {
        if busy.get() {
            return;
        }
        let target = index as i32 + delta;
        let len = segment_states.with(|list| list.len()) as i32;
        if target < 0 || target >= len {
            return;
        }
        segment_states.update(|list| list.swap(index, target as usize));
        let joined = segment_states
            .get_untracked()
            .iter()
            .map(|item| item.text.clone())
            .collect::<Vec<_>>()
            .join("\n");
        skip_text_sync.set(Some(joined.clone()));
        text.set(joined);
    };

    let apply_preset = move |speed_value: f64, steps_value: f64, guidance_value: f64| {
        speed.set(speed_value);
        steps.set(steps_value);
        guidance.set(guidance_value);
    };

    view! {
        <div class="app">
            <div class="app-body" class:hidden=move || !shell_visible()>
            <header class="topbar">
                <div class="brand">
                    <div class="brand-mark"><Mic size=19 /></div>
                    <div class="brand-text">
                        <span class="brand-name">"Lukuma"</span>
                        <span class="brand-sub">"Voice Creator"</span>
                    </div>
                </div>

                <div class="topbar-center">
                    <div class="view-switch">
                        <button
                            class=move || if section.get() == Section::Projects { "switch-tab active" } else { "switch-tab" }
                            on:click=move |_| section.set(Section::Projects)
                        >
                            "Proyectos"
                        </button>
                        <button
                            class=move || if section.get() == Section::Voices { "switch-tab active" } else { "switch-tab" }
                            on:click=move |_| section.set(Section::Voices)
                        >
                            "Voces"
                        </button>
                    </div>
                </div>

                <div class="topbar-right">
                    <div class=status_class title=move || status.get().message>
                        <span class="status-dot"></span>
                        <span>{status_label}</span>
                    </div>
                    <div
                        class="metrics"
                        title=move || {
                            let metrics = metrics.get();
                            let gpu = metrics
                                .gpu_percent
                                .map(|value| format!("{value:.0}%"))
                                .unwrap_or_else(|| "—".to_string());
                            format!(
                                "CPU {:.0}% · GPU {} · RAM {:.1}/{:.1} GB ({:.0}%) · Térmica {}",
                                metrics.cpu_percent,
                                gpu,
                                metrics.ram_used_bytes as f64 / 1_000_000_000.0,
                                metrics.ram_total_bytes as f64 / 1_000_000_000.0,
                                metrics.ram_percent,
                                if metrics.thermal_state.is_empty() {
                                    "—"
                                } else {
                                    metrics.thermal_state.as_str()
                                },
                            )
                        }
                    >
                        {move || {
                            let metrics = metrics.get();
                            view! {
                                <Metric
                                    label="CPU"
                                    display=format!("{:.0}%", metrics.cpu_percent)
                                    percent=metrics.cpu_percent
                                    color="#7dd3fc"
                                />
                                <Metric
                                    label="GPU"
                                    display=metrics
                                        .gpu_percent
                                        .map(|value| format!("{value:.0}%"))
                                        .unwrap_or_else(|| "—".to_string())
                                    percent=metrics.gpu_percent.unwrap_or(0.0)
                                    color="#c4b5fd"
                                />
                                <Metric
                                    label="RAM"
                                    display=format!("{:.0}%", metrics.ram_percent)
                                    percent=metrics.ram_percent
                                    color="#6ee7b7"
                                />
                            }
                        }}
                    </div>
                    <button class="icon-btn" title="Ajustes" on:click=move |_| settings_open.set(true)>
                        <Settings size=17 />
                    </button>
                </div>
            </header>

            <div class="shell" class:hidden=move || section.get() != Section::Voices>
                <aside class="sidebar">
                    <div class="side-tabs">
                        <button
                            class=move || if side_tab.get() == SideTab::Voices { "side-tab active" } else { "side-tab" }
                            on:click=move |_| side_tab.set(SideTab::Voices)
                        >
                            "Voces"
                        </button>
                        <button
                            class=move || if side_tab.get() == SideTab::History { "side-tab active" } else { "side-tab" }
                            on:click=move |_| side_tab.set(SideTab::History)
                        >
                            "Historial"
                        </button>
                    </div>

                    <div class="side-scroll" class:hidden=move || side_tab.get() != SideTab::Voices>
                        <div class="side-label">"Voces"</div>
                        <button
                            class=move || if selected_voice.get().is_none() { "voice-item active" } else { "voice-item" }
                            disabled=move || busy.get()
                            on:click=move |_| {
                                selected_voice.set(None);
                                voice_sample_src.set(None);
                                reset_generated_audio();
                                ui_message.set("Sintetizando con voz automática.".to_string());
                            }
                        >
                            <span class="avatar auto">"A"</span>
                            <span class="voice-copy">
                                <span class="voice-name">"Voz automática"</span>
                                <span class="voice-meta">"Sin referencia"</span>
                            </span>
                        </button>
                        {move || {
                            voices
                                .get()
                                .into_iter()
                                .map(|voice| {
                                    let active = {
                                        let id = voice.id.clone();
                                        move || selected_voice.get().as_deref() == Some(id.as_str())
                                    };
                                    let select_id = voice.id.clone();
                                    let select_name = voice.name.clone();
                                    let delete_id = voice.id.clone();
                                    let delete_name = voice.name.clone();
                                    let designed = voice.is_designed();
                                    let meta = voice.meta();
                                    let name = voice.name;
                                    view! {
                                        <div class="voice-row">
                                            <button
                                                class=move || if active() { "voice-item active" } else { "voice-item" }
                                                disabled=move || busy.get()
                                                on:click=move |_| {
                                                    selected_voice.set(Some(select_id.clone()));
                                                    voice_sample_src.set(None);
                                                    reset_generated_audio();
                                                    ui_message.set(format!("Voz seleccionada: {select_name}"));
                                                }
                                            >
                                                <span class=format!("avatar {}", if designed { "designed" } else { "cloned" })>
                                                    {if designed {
                                                        view! { <Sparkles size=14 /> }.into_any()
                                                    } else {
                                                        view! { <Mic size=14 /> }.into_any()
                                                    }}
                                                </span>
                                                <span class="voice-copy">
                                                    <span class="voice-name">{name}</span>
                                                    <span class="voice-meta">{meta}</span>
                                                </span>
                                            </button>
                                            <button
                                                class="voice-delete"
                                                title="Eliminar voz"
                                                aria-label=format!("Eliminar {delete_name}")
                                                on:click=move |_| arm_delete_voice(delete_id.clone())
                                            >
                                                <Trash size=13 />
                                            </button>
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                        <button class="voice-item new" disabled=move || busy.get() on:click=open_voice_modal>
                            <span class="avatar plus"><Plus size=14 /></span>
                            <span class="voice-name">"Nueva voz"</span>
                        </button>
                        <p class="side-note">"Clona una voz con audio o diseña una voz nueva con atributos. Cada voz guarda su propio historial."</p>
                    </div>

                    <div class="side-scroll" class:hidden=move || side_tab.get() != SideTab::History>
                        <div class="history-head">
                            <div class="side-label">"Audios finales"</div>
                            <div class="history-tools">
                                <button class="icon-btn small" title="Abrir carpeta" on:click=open_history_dir_action>
                                    <Folder size=15 />
                                </button>
                                <button class="icon-btn small" title="Actualizar" on:click=move |_| refresh_history()>
                                    <Refresh size=15 />
                                </button>
                            </div>
                        </div>
                        {move || {
                            selected_history()
                                .map(|entry| {
                                    view! {
                                        <div class="history-player">
                                            <div class="history-player-head">
                                                <span class="history-player-title">{entry.title.clone()}</span>
                                                <span class="history-meta">
                                                    {format!("{} · {:.1} s", entry.voice_name, entry.duration)}
                                                </span>
                                            </div>
                                            {move || {
                                                history_audio_src
                                                    .get()
                                                    .map(|src| view! { <audio class="history-audio" controls autoplay src=src></audio> })
                                            }}
                                            <div class="history-actions">
                                                <button class="ghost-btn small" on:click=reuse_history>
                                                    <Refresh size=13 />
                                                    "Reusar"
                                                </button>
                                                <button class="ghost-btn small" on:click=reveal_history_action>
                                                    <Folder size=13 />
                                                    "Revelar"
                                                </button>
                                            </div>
                                        </div>
                                    }
                                })
                        }}
                        {move || {
                            let entries = history_entries.get();
                            if entries.is_empty() {
                                view! {
                                    <p class="side-note">
                                        "Aún no hay audios finales. Sintetiza uno y aparecerá aquí."
                                    </p>
                                }
                                    .into_any()
                            } else {
                                entries
                                    .into_iter()
                                    .map(|entry| {
                                        let active = {
                                            let id = entry.id.clone();
                                            move || history_selected.get().as_deref() == Some(id.as_str())
                                        };
                                        let play_id = entry.id.clone();
                                        let date = if entry.created_label.is_empty() {
                                            history_date(&entry.created)
                                        } else {
                                            entry.created_label.clone()
                                        };
                                        let title = entry.title.clone();
                                        let meta = format!("{} · {:.1} s", entry.voice_name, entry.duration);
                                        let delete_entry = entry.clone();
                                        let delete_label = format!("Eliminar audio {}", entry.title);
                                        view! {
                                            <div class="history-row">
                                                <button
                                                    class=move || if active() { "history-item active" } else { "history-item" }
                                                    on:click=move |_| play_history(play_id.clone())
                                                >
                                                    <span class="history-date">{date}</span>
                                                    <span class="history-text">{title}</span>
                                                    <span class="history-meta">{meta}</span>
                                                </button>
                                                <button
                                                    class="history-delete"
                                                    title="Eliminar audio"
                                                    aria-label=delete_label
                                                    on:click=move |_| arm_delete_history(delete_entry.clone())
                                                >
                                                    <Trash size=13 />
                                                </button>
                                            </div>
                                        }
                                    })
                                    .collect_view()
                                    .into_any()
                            }
                        }}
                        <p class="side-note">"Solo audios finales, sin filtros."</p>
                    </div>

                    <div class="side-footer">
                        <span class="status-dot"></span>
                        <span>"MLX · Apple Silicon"</span>
                    </div>
                </aside>

                <main class="main">
                    <div class="main-scroll">
                        <div>
                            <div class="voice-header">
                                <div>
                                    <div class="eyebrow">"Voz seleccionada"</div>
                                    <h1>{voice_title}</h1>
                                    <p class="voice-sub">{voice_subtitle}</p>
                                </div>
                                <button
                                    class="ghost-btn"
                                    class:hidden=move || selected_profile().map(|voice| voice.is_designed()).unwrap_or(false)
                                    disabled=move || selected_voice.get().is_none() || busy.get()
                                    on:click=play_sample
                                >
                                    <Play size=13 />
                                    "Muestra"
                                </button>
                            </div>
                            {move || {
                                voice_sample_src
                                    .get()
                                    .map(|src| {
                                        view! { <audio class="sample-audio" controls autoplay src=src></audio> }
                                    })
                            }}

                            <div class="text-toolbar">
                                <span class="section-label">"Texto"</span>
                                <div class="toolbar-actions">
                                    <button
                                        class="ghost-btn"
                                        on:click=move |_| {
                                            status.update(|s| {
                                                s.state = EngineState::Ready;
                                                s.message = "Importar texto: llega en el Slice 4.".to_string();
                                            });
                                        }
                                    >
                                        <Upload size=14 />
                                        "Importar texto"
                                    </button>
                                    <select
                                        class="mini-select"
                                        prop:value=move || tag.get()
                                        on:change=move |ev| {
                                            let value = event_target_value(&ev);
                                            tag.set(value.clone());
                                            if !value.is_empty() {
                                                let current = text.get();
                                                let next = if current.trim().is_empty() {
                                                    value
                                                } else {
                                                    format!("{current}\n{value}")
                                                };
                                                text.set(next);
                                                tag.set(String::new());
                                            }
                                        }
                                    >
                                        {TAGS
                                            .iter()
                                            .map(|(value, label)| {
                                                view! { <option value=*value>{*label}</option> }
                                            })
                                            .collect_view()}
                                    </select>
                                </div>
                            </div>

                            <textarea
                                class="editor-text"
                                rows="7"
                                disabled=move || busy.get()
                                placeholder="Escribe o pega aquí el texto que quieres sintetizar…"
                                prop:value=move || text.get()
                                on:input=move |ev| text.set(event_target_value(&ev))
                            ></textarea>

                            <div class="meta-row">
                                <span>{move || {
                                    let count = segment_states.get().len();
                                    if count == 0 {
                                        "Se segmentará automáticamente".to_string()
                                    } else {
                                        format!("{count} segmentos · {}", eta())
                                    }
                                }}</span>
                                <span class="meta-right">
                                    <span>{char_count}</span>
                                    <button
                                        class="ghost-btn small eta-calibrate"
                                        title=move || {
                                            let calibration = calibration.get();
                                            format!(
                                                "RTF {:.2}× · {} medida{}",
                                                calibration.rtf,
                                                calibration.samples,
                                                if calibration.samples == 1 { "" } else { "s" },
                                            )
                                        }
                                        disabled=move || calibration_busy.get() || busy.get()
                                        on:click=calibrate_eta_action
                                    >
                                        {move || {
                                            if calibration_busy.get() {
                                                "Calibrando…".to_string()
                                            } else {
                                                "Calibrar ETA".to_string()
                                            }
                                        }}
                                    </button>
                                </span>
                            </div>
                            {move || {
                                gen_progress
                                    .get()
                                    .map(|progress| {
                                        view! {
                                            <div class="generation-progress">
                                                <div class="progress-meta">
                                                    <span>
                                                        {format!(
                                                            "Segmento {}/{}",
                                                            (progress.done + 1).min(progress.total),
                                                            progress.total,
                                                        )}
                                                    </span>
                                                    <span>{format!("~{:.0} s restantes", progress.remaining)}</span>
                                                </div>
                                                <div class="progress-track">
                                                    <div
                                                        class="progress-fill"
                                                        style=format!("width:{:.1}%", progress.percent)
                                                    ></div>
                                                </div>
                                            </div>
                                        }
                                    })
                            }}

                            <div class="segments">
                                {move || {
                                    let segments = segment_states.get();
                                    let total = segments.len();
                                    segments
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, segment)| {
                                            let segment_eta = calibration
                                                .get()
                                                .estimate_seconds(&segment.text, steps.get());
                                            let status_label = match segment.status {
                                                SegmentStatus::Idle => {
                                                    if segment.audio_b64.is_some() {
                                                        format!("{:.1} s", segment.duration)
                                                    } else {
                                                        match segment_eta {
                                                            Some(seconds) => {
                                                                format!("Pendiente · ~{seconds:.1} s")
                                                            }
                                                            None => "Pendiente".to_string(),
                                                        }
                                                    }
                                                }
                                                SegmentStatus::Generating => match segment_eta {
                                                    Some(seconds) => {
                                                        format!("Generando… · ~{seconds:.1} s")
                                                    }
                                                    None => "Generando…".to_string(),
                                                },
                                                SegmentStatus::Ready => {
                                                    format!("{:.1} s", segment.duration)
                                                }
                                                SegmentStatus::Error => "Error".to_string(),
                                            };
                                            let status_class = match segment.status {
                                                SegmentStatus::Ready => "segment-time ok",
                                                SegmentStatus::Generating => "segment-time busy",
                                                SegmentStatus::Error => "segment-time err",
                                                SegmentStatus::Idle => "segment-time",
                                            };
                                            let audio_src = segment
                                                .audio_b64
                                                .map(|audio| format!("data:audio/wav;base64,{audio}"));
                                            let text = segment.text;
                                            let can_down = index + 1 < total;
                                            view! {
                                                <div class="segment">
                                                    <div class="segment-head">
                                                        <span>{format!("Segmento {}", index + 1)}</span>
                                                        <span class=status_class>{status_label}</span>
                                                    </div>
                                                    <p class="segment-text">{text}</p>
                                                    <div class="segment-actions">
                                                        <button
                                                            class="icon-btn small"
                                                            title="Subir segmento"
                                                            aria-label=format!("Subir segmento {}", index + 1)
                                                            disabled=move || busy.get() || index == 0
                                                            on:click=move |_| move_segment(index, -1)
                                                        >
                                                            <ChevronUp size=14 />
                                                        </button>
                                                        <button
                                                            class="icon-btn small"
                                                            title="Bajar segmento"
                                                            aria-label=format!("Bajar segmento {}", index + 1)
                                                            disabled=move || busy.get() || !can_down
                                                            on:click=move |_| move_segment(index, 1)
                                                        >
                                                            <ChevronDown size=14 />
                                                        </button>
                                                        <button
                                                            class="ghost-btn small"
                                                            title="Regenerar este segmento"
                                                            disabled=move || busy.get() || calibration_busy.get()
                                                            on:click=move |_| regenerate_segment(index)
                                                        >
                                                            <Refresh size=13 />
                                                            "Regenerar"
                                                        </button>
                                                    </div>
                                                    {audio_src
                                                        .map(|src| {
                                                            view! { <audio class="segment-audio" controls src=src></audio> }
                                                        })}
                                                </div>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                            <div class="empty-segments" class:hidden=move || !text.get().trim().is_empty()>
                                "La segmentación automática aparecerá aquí cuando escribas el texto."
                            </div>

                            <p class="status-line">{move || ui_message.get()}</p>

                            <div
                                class="voice-history"
                                class:hidden=move || selected_voice.get().is_none()
                            >
                                <div class="voice-history-head">
                                    <span class="section-label">"Historial de esta voz"</span>
                                    <button
                                        class="ghost-btn small"
                                        on:click=move |_| side_tab.set(SideTab::History)
                                    >
                                        "Ver historial global"
                                    </button>
                                </div>
                                {move || {
                                    selected_voice_history()
                                        .map(|entry| {
                                            view! {
                                                <div class="voice-history-player">
                                                    <div class="history-player-head">
                                                        <span class="history-player-title">{entry.title.clone()}</span>
                                                        <span class="history-meta">
                                                            {format!("{} · {:.1} s", entry.voice_name, entry.duration)}
                                                        </span>
                                                    </div>
                                                    {move || {
                                                        voice_history_audio
                                                            .get()
                                                            .map(|src| view! { <audio class="history-audio" controls autoplay src=src></audio> })
                                                    }}
                                                    <div class="history-actions">
                                                        <button class="ghost-btn small" on:click=reuse_history>
                                                            <Refresh size=13 />
                                                            "Reusar"
                                                        </button>
                                                        <button class="ghost-btn small" on:click=reveal_history_action>
                                                            <Folder size=13 />
                                                            "Revelar"
                                                        </button>
                                                    </div>
                                                </div>
                                            }
                                        })
                                }}
                                {move || {
                                    let entries = voice_history_entries();
                                    if entries.is_empty() {
                                        view! {
                                            <p class="side-note">
                                                "Aún no hay audios generados con esta voz."
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        entries
                                            .into_iter()
                                            .take(6)
                                            .map(|entry| {
                                                let play = entry.clone();
                                                let delete = entry.clone();
                                                let delete_label = format!("Eliminar audio {}", entry.title);
                                                let date = if entry.created_label.is_empty() {
                                                    history_date(&entry.created)
                                                } else {
                                                    entry.created_label.clone()
                                                };
                                                let duration = entry.duration;
                                                let title = entry.title;
                                                view! {
                                                    <div class="history-row">
                                                        <button
                                                            class="history-item"
                                                            on:click=move |_| play_voice_history(play.clone())
                                                        >
                                                            <span class="history-date">{date}</span>
                                                            <span class="history-text">{title}</span>
                                                            <span class="history-meta">{format!("{duration:.1} s")}</span>
                                                        </button>
                                                        <button
                                                            class="history-delete"
                                                            title="Eliminar audio"
                                                            aria-label=delete_label
                                                            on:click=move |_| arm_delete_history(delete.clone())
                                                        >
                                                            <Trash size=13 />
                                                        </button>
                                                    </div>
                                                }
                                            })
                                            .collect_view()
                                            .into_any()
                                    }
                                }}
                            </div>
                        </div>

                    </div>

                    <div class="bottom-area">
                        <div class="params-popover" class:hidden=move || !params_open.get()>
                            <div class="params-head">
                                <span>"Parámetros"</span>
                                <button class="icon-btn small" on:click=move |_| params_open.set(false)>
                                    <Close size=14 />
                                </button>
                            </div>
                            <div class="preset-row">
                                <button class="pill-btn" on:click=move |_| apply_preset(1.05, 16.0, 2.0)>
                                    "Rápido"
                                </button>
                                <button class="pill-btn active" on:click=move |_| apply_preset(1.0, 32.0, 2.0)>
                                    "Normal"
                                </button>
                                <button class="pill-btn" on:click=move |_| apply_preset(0.95, 48.0, 2.0)>
                                    "Alta"
                                </button>
                            </div>
                            <ParamSlider
                                label="Velocidad"
                                min=0.5
                                max=2.0
                                step=0.01
                                value=speed
                                decimals=2
                                suffix="×"
                                hint="1.0 = normal · >1 más rápido · <1 más lento"
                            />
                            <ParamSlider
                                label="Pasos de inferencia"
                                min=4.0
                                max=64.0
                                step=1.0
                                value=steps
                                decimals=0
                                hint="Más pasos = más calidad, más lento"
                            />
                            <ParamSlider
                                label="Guidance"
                                min=0.0
                                max=4.0
                                step=0.1
                                value=guidance
                                decimals=1
                                hint="Fuerza de la guía (CFG)"
                            />
                            <p class="params-note">
                                "El ETA usa el RTF medido del motor y se recalibra automáticamente con cada síntesis."
                            </p>
                        </div>

                        <div class="bottom-bar">
                            <select
                                class="lang-select"
                                prop:value=move || language.get()
                                on:change=move |ev| {
                                    language.set(event_target_value(&ev));
                                    reset_generated_audio();
                                }
                            >
                                {LANGS
                                    .iter()
                                    .map(|(code, label)| view! { <option value=*code>{*label}</option> })
                                    .collect_view()}
                            </select>
                            <button
                                class=move || if params_open.get() { "params-btn active" } else { "params-btn" }
                                on:click=move |_| params_open.update(|open| *open = !*open)
                            >
                                <Sliders size=15 />
                                "Parámetros"
                            </button>
                            <div class="bottom-spacer"></div>
                            <span class="eta-label">
                                {move || {
                                    gen_progress
                                        .get()
                                        .map(|progress| format!("~{:.0} s restantes", progress.remaining))
                                        .unwrap_or_else(&eta)
                                }}
                            </span>
                            <button
                                class="btn-primary"
                                disabled=move || {
                                    busy.get()
                                        || calibration_busy.get()
                                        || text.get().trim().is_empty()
                                }
                                on:click=move |_| generate()
                            >
                                {move || {
                                    if busy.get() {
                                        "Generando…".to_string()
                                    } else if calibration_busy.get() {
                                        "Calibrando…".to_string()
                                    } else {
                                        "Sintetizar audio".to_string()
                                    }
                                }}
                            </button>
                        </div>
                    </div>
                </main>
            </div>

            <div class="projects-shell" class:hidden=move || section.get() != Section::Projects>
                {move || {
                    if let Some(data) = open_project.get() {
                        let project_path = data.path.clone();
                        let reveal_path = project_path.clone();
                        let span = (data.project.duration.max(1.0) + 2.0).max(6.0);
                        let project_duration = data.project.duration.max(0.0);
                        let lane_count = data.project.lanes.len();
                        view! {
                            <div class="project-editor">
                                <div class="project-editor-head">
                                    <button
                                        class="ghost-btn"
                                        on:click=move |_| {
                                            open_project.set(None);
                                            refresh_projects();
                                        }
                                    >
                                        "← Proyectos"
                                    </button>
                                    <div class="project-title">
                                        <div class="eyebrow">"Proyecto"</div>
                                        <h1>{data.name.clone()}</h1>
                                        <p class="voice-sub">
                                            {format!(
                                                "{:.2} s · {} Hz · {} canal{}",
                                                data.project.duration,
                                                data.project.sample_rate,
                                                lane_count,
                                                if lane_count == 1 { "" } else { "es" },
                                            )}
                                        </p>
                                    </div>
                                    <div class="project-actions">
                                        <button
                                            class="ghost-btn"
                                            disabled=move || project_busy.get()
                                            on:click=export_project_action
                                        >
                                            <Download size=14 />
                                            "Exportar WAV"
                                        </button>
                                        <button
                                            class="ghost-btn"
                                            on:click=move |_| {
                                                let path = reveal_path.clone();
                                                spawn_local(async move {
                                                    if let Err(err) = bridge::reveal_project(path).await {
                                                        project_error.set(err);
                                                    }
                                                });
                                            }
                                        >
                                            <Folder size=14 />
                                            "Revelar"
                                        </button>
                                    </div>
                                </div>

                                {move || {
                                    (!project_error.get().is_empty())
                                        .then(|| view! { <p class="form-error project-error">{project_error.get()}</p> })
                                }}
                                {move || {
                                    open_project
                                        .get()
                                        .and_then(|data| {
                                            data.validation
                                                .into_iter()
                                                .find(|issue| issue.severity == Severity::Error)
                                                .map(|issue| {
                                                    view! { <p class="form-error project-error">{issue.message}</p> }
                                                })
                                        })
                                }}
                                {move || {
                                    (!project_notice.get().is_empty())
                                        .then(|| view! { <p class="project-notice">{project_notice.get()}</p> })
                                }}

                                <div class="project-body">
                                    <aside class="media-panel">
                                        <div class="media-head">
                                            <span class="section-label">"Media"</span>
                                            <div class="history-tools">
                                                <button
                                                    class="ghost-btn small"
                                                    disabled=move || project_busy.get()
                                                    on:click=move |_| {
                                                        project_gen_error.set(String::new());
                                                        project_generate_open.set(true);
                                                    }
                                                >
                                                    <Sparkles size=13 />
                                                    "Generar"
                                                </button>
                                                <label class="icon-btn small media-import" title="Importar audio">
                                                    <Upload size=15 />
                                                    <input
                                                        type="file"
                                                        class="file-input"
                                                        accept="audio/*,.wav,.mp3,.m4a,.aac,.flac,.ogg,.aiff"
                                                        on:change=handle_project_file
                                                    />
                                                </label>
                                                <button
                                                    class="ghost-btn small"
                                                    disabled=move || project_busy.get()
                                                    on:click=move |_| project_history_picker_open.set(true)
                                                >
                                                    "Del historial"
                                                </button>
                                            </div>
                                        </div>
                                        {move || {
                                            project_media_audio
                                                .get()
                                                .map(|src| {
                                                    view! {
                                                        <div class="media-player">
                                                            <span class="history-meta">
                                                                {project_media_playing.get().unwrap_or_default()}
                                                            </span>
                                                            <audio class="history-audio" controls autoplay src=src></audio>
                                                        </div>
                                                    }
                                                })
                                        }}
                                        <div class="media-list">
                                            {data
                                                .project
                                                .clips
                                                .iter()
                                                .map(|clip| {
                                                    let usage = data
                                                        .project
                                                        .entries
                                                        .iter()
                                                        .filter(|entry| {
                                                            entry
                                                                .raw
                                                                .as_ref()
                                                                .map(|raw| raw.clip_id == clip.id)
                                                                .unwrap_or(false)
                                                        })
                                                        .count();
                                                    let label = clip
                                                        .name
                                                        .clone()
                                                        .unwrap_or_else(|| clip.file.clone());
                                                    let play_id = clip.id.clone();
                                                    let add_id = clip.id.clone();
                                                    let remove_id = clip.id.clone();
                                                    let delete_label = label.clone();
                                                    let origin = clip.origin.clone().unwrap_or_else(|| "media".to_string());
                                                    let meta = format!(
                                                        "{:.1} s · {} · {} uso{}",
                                                        clip.duration,
                                                        origin,
                                                        usage,
                                                        if usage == 1 { "" } else { "s" },
                                                    );
                                                    let voice = clip
                                                        .voice
                                                        .as_ref()
                                                        .and_then(|id| data.project.voices.iter().find(|voice| &voice.id == id))
                                                        .map(|voice| voice.name.clone());
                                                    view! {
                                                        <div class="media-item">
                                                            <div class="media-copy">
                                                                <span class="media-name">{label}</span>
                                                                <span class="media-meta">
                                                                    {voice.map(|voice| format!("{voice} · {meta}")).unwrap_or(meta)}
                                                                </span>
                                                            </div>
                                                            <div class="media-actions">
                                                                <button
                                                                    class="icon-btn small"
                                                                    title="Escuchar"
                                                                    on:click=move |_| play_project_media(play_id.clone())
                                                                >
                                                                    <Play size=13 />
                                                                </button>
                                                                <button
                                                                    class="icon-btn small"
                                                                    title="Añadir al canal activo"
                                                                    disabled=move || project_busy.get()
                                                                    on:click=move |_| add_media_action(add_id.clone())
                                                                >
                                                                    <Plus size=14 />
                                                                </button>
                                                                <button
                                                                    class="icon-btn small"
                                                                    title="Eliminar de Media"
                                                                    disabled=move || usage != 0 || project_busy.get()
                                                                    on:click=move |_| {
                                                                        arm_media_delete(remove_id.clone(), delete_label.clone())
                                                                    }
                                                                >
                                                                    <Trash size=13 />
                                                                </button>
                                                            </div>
                                                        </div>
                                                    }
                                                })
                                                .collect_view()}
                                            {data.project.clips.is_empty().then(|| view! {
                                                <p class="side-note">"Importa un audio o añade uno del historial."</p>
                                            })}
                                        </div>
                                    </aside>

                                    <section class="timeline-panel">
                                        <div class="timeline-head">
                                            <div>
                                                <span class="section-label">"Timeline"</span>
                                                <span class="history-meta">
                                                    {format!("Canal activo: {}", active_lane.get())}
                                                </span>
                                            </div>
                                            <div class="timeline-actions">
                                                <button
                                                    class="ghost-btn small preview-btn"
                                                    disabled=move || preview_busy.get()
                                                    on:click=preview_action
                                                >
                                                    {move || {
                                                        if preview_playing.get() {
                                                            view! { <Pause size=13 /> }.into_any()
                                                        } else {
                                                            view! { <Play size=13 /> }.into_any()
                                                        }
                                                    }}
                                                    {move || {
                                                        if preview_busy.get() {
                                                            "Mezclando…".to_string()
                                                        } else if preview_playing.get() {
                                                            "Pausa".to_string()
                                                        } else {
                                                            "Preview".to_string()
                                                        }
                                                    }}
                                                </button>
                                                <button
                                                    class=move || {
                                                        if snap_enabled.get() {
                                                            "ghost-btn small snap-toggle active"
                                                        } else {
                                                            "ghost-btn small snap-toggle"
                                                        }
                                                    }
                                                    title="Snap a clips y rejilla (Alt lo desactiva)"
                                                    on:click=move |_| snap_enabled.update(|value| *value = !*value)
                                                >
                                                    <Magnet size=13 />
                                                    "Snap"
                                                </button>
                                                <div class="zoom-controls">
                                                    <button
                                                        class="icon-btn small"
                                                        title="Alejar"
                                                        disabled={move || timeline_zoom.get() <= 1.0}
                                                        on:click=move |_| {
                                                            timeline_zoom
                                                                .update(|zoom| *zoom = (*zoom - 0.25).max(1.0));
                                                        }
                                                    >
                                                        "−"
                                                    </button>
                                                    <span class="zoom-label">
                                                        {move || format!("{:.1}×", timeline_zoom.get())}
                                                    </span>
                                                    <button
                                                        class="icon-btn small"
                                                        title="Acercar"
                                                        disabled={move || timeline_zoom.get() >= 4.0}
                                                        on:click=move |_| {
                                                            timeline_zoom
                                                                .update(|zoom| *zoom = (*zoom + 0.25).min(4.0));
                                                        }
                                                    >
                                                        "+"
                                                    </button>
                                                </div>
                                                <button
                                                    class="ghost-btn small"
                                                    disabled=move || project_busy.get()
                                                    on:click=add_lane_action
                                                >
                                                    <Plus size=14 />
                                                    "Canal"
                                                </button>
                                            </div>
                                        </div>
                                        <div class="timeline-scroll">
                                            <div
                                                class="timeline-canvas"
                                                style=move || {
                                                    format!("width:{:.1}%", timeline_zoom.get() * 100.0)
                                                }
                                            >
                                            <div
                                                class="timeline-ruler"
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    if let Some(ratio) = event_ratio(&ev) {
                                                        let time = (ratio * span).min(project_duration);
                                                        playhead.set(time);
                                                        if let Some(audio) = preview_audio.get() {
                                                            audio.set_current_time(time);
                                                        }
                                                    }
                                                }
                                            >
                                                <span>"0.0 s"</span>
                                                <span>{format!("{:.1} s", span / 2.0)}</span>
                                                <span>{format!("{:.1} s", span)}</span>
                                                <span
                                                    class="ruler-playhead"
                                                    style=move || {
                                                        format!(
                                                            "left:{:.3}%",
                                                            (playhead.get() / span * 100.0).clamp(0.0, 100.0),
                                                        )
                                                    }
                                                ></span>
                                            </div>
                                            {data
                                                .project
                                                .lanes
                                                .iter()
                                                .map(|lane| {
                                                    let lane_id = lane.id.clone();
                                                    let lane_id_active = lane_id.clone();
                                                    let lane_id_mute = lane_id.clone();
                                                    let lane_id_gain = lane_id.clone();
                                                    let lane_id_delete = lane_id.clone();
                                                    let muted = lane.mute;
                                                    let gain = lane.gain;
                                                    let name = lane.name.clone();
                                                    let can_delete = data.project.lanes.len() > 1;
                                                    let entries = data
                                                        .project
                                                        .entries
                                                        .iter()
                                                        .enumerate()
                                                        .filter(|(_, entry)| entry.lane.as_deref() == Some(lane.id.as_str()))
                                                        .collect::<Vec<_>>();
                                                    let lane_entries = data
                                                        .project
                                                        .entries
                                                        .iter()
                                                        .enumerate()
                                                        .filter(|(_, entry)| {
                                                            entry.lane.as_deref() == Some(lane.id.as_str())
                                                                && entry.track.is_audio()
                                                        })
                                                        .map(|(_, entry)| entry.clone())
                                                        .collect::<Vec<_>>();
                                                    view! {
                                                        <div
                                                            class=move || if active_lane.get() == lane_id_active { "lane-row active" } else { "lane-row" }
                                                            on:click=move |_| active_lane.set(lane_id.clone())
                                                        >
                                                            <div class="lane-head">
                                                                <span class="lane-name">{name}</span>
                                                                <div class="lane-tools">
                                                                    <button
                                                                        class=if muted { "lane-toggle muted" } else { "lane-toggle" }
                                                                        title="Mute"
                                                                        on:click=move |_| toggle_lane_mute(lane_id_mute.clone(), !muted)
                                                                    >
                                                                        "M"
                                                                    </button>
                                                                    <input
                                                                        class="lane-gain"
                                                                        type="number"
                                                                        min="0"
                                                                        max="2"
                                                                        step="0.05"
                                                                        prop:value=format!("{gain:.2}")
                                                                        on:change=move |ev| {
                                                                            if let Ok(value) = event_target_value(&ev).parse::<f32>() {
                                                                                if (value - gain).abs() > 0.001 {
                                                                                    set_lane_gain(lane_id_gain.clone(), value);
                                                                                }
                                                                            }
                                                                        }
                                                                    />
                                                                    <button
                                                                        class="lane-delete"
                                                                        title="Eliminar canal"
                                                                        disabled=!can_delete
                                                                        on:click=move |_| delete_lane_action(lane_id_delete.clone())
                                                                    >
                                                                        <Trash size=12 />
                                                                    </button>
                                                                </div>
                                                            </div>
                                                            <div
                                                                class="lane-track"
                                                                on:click=move |ev: web_sys::MouseEvent| {
                                                                    if event_targets_clip(&ev) {
                                                                        return;
                                                                    }
                                                                    if let Some(ratio) = event_ratio(&ev) {
                                                                        let time = (ratio * span).min(project_duration);
                                                                        playhead.set(time);
                                                                        if let Some(audio) = preview_audio.get() {
                                                                            audio.set_current_time(time);
                                                                        }
                                                                    }
                                                                }
                                                            >
                                                                {entries
                                                                    .into_iter()
                                                                    .map(|(index, entry)| {
                                                                        let entry_data = entry.clone();
                                                                        let entry_in = entry.in_point;
                                                                        let entry_out = entry.out_point;
                                                                        let entry_fade_in = entry.fade_in;
                                                                        let entry_fade_out = entry.fade_out;
                                                                        let clip_duration = entry
                                                                            .raw
                                                                            .as_ref()
                                                                            .and_then(|raw| {
                                                                                data.project
                                                                                    .clips
                                                                                    .iter()
                                                                                    .find(|clip| clip.id == raw.clip_id)
                                                                                    .map(|clip| clip.duration)
                                                                            })
                                                                            .unwrap_or_else(|| entry.duration());
                                                                        let raw_in = entry.raw.as_ref().map(|raw| raw.in_point).unwrap_or(0.0);
                                                                        let raw_out = entry.raw.as_ref().map(|raw| raw.out_point).unwrap_or(entry.duration());
                                                                        let prev_end = lane_entries
                                                                            .iter()
                                                                            .filter(|other| other.out_point <= entry.in_point + 0.0001)
                                                                            .map(|other| other.out_point)
                                                                            .fold(0.0f64, f64::max);
                                                                        let next_start = lane_entries
                                                                            .iter()
                                                                            .filter(|other| other.in_point >= entry.out_point - 0.0001)
                                                                            .map(|other| other.in_point)
                                                                            .fold(span, f64::min);
                                                                        let trim_start_lo = (entry.in_point - raw_in).max(prev_end).max(0.0);
                                                                        let trim_start_hi = (entry.out_point - MIN_CLIP_SECONDS).max(trim_start_lo);
                                                                        let trim_end_lo = entry.in_point + MIN_CLIP_SECONDS;
                                                                        let trim_end_hi = (entry.out_point + (clip_duration - raw_out))
                                                                            .min(next_start)
                                                                            .max(trim_end_lo);
                                                                        let mut edges = data
                                                                            .project
                                                                            .entries
                                                                            .iter()
                                                                            .enumerate()
                                                                            .filter(|(other, _)| *other != index)
                                                                            .flat_map(|(_, other)| [other.in_point, other.out_point])
                                                                            .collect::<Vec<_>>();
                                                                        edges.push(0.0);
                                                                        edges.push(span);
                                                                        let entry_body = entry_data.clone();
                                                                        let entry_trim_left = entry_data.clone();
                                                                        let entry_trim_right = entry_data.clone();
                                                                        let entry_fade_left = entry_data.clone();
                                                                        let entry_fade_right = entry_data.clone();
                                                                        let lane_body = lane.id.clone();
                                                                        let lane_trim_left = lane.id.clone();
                                                                        let lane_trim_right = lane.id.clone();
                                                                        let lane_fade_left = lane.id.clone();
                                                                        let lane_fade_right = lane.id.clone();
                                                                        let edges_body = edges.clone();
                                                                        let edges_trim_left = edges.clone();
                                                                        let edges_trim_right = edges.clone();
                                                                        let edges_fade_left = edges.clone();
                                                                        let edges_fade_right = edges;
                                                                        let live = move || clip_drag.get().filter(|drag| drag.index == index);
                                                                        let is_selected = move || selected_entry.get() == Some(index);
                                                                        let fade_in_style = move || {
                                                                            let drag = live();
                                                                            let (start, end) = drag
                                                                                .as_ref()
                                                                                .map(|drag| (drag.cur_in, drag.cur_out))
                                                                                .unwrap_or((entry_in, entry_out));
                                                                            let fade = drag
                                                                                .as_ref()
                                                                                .map(|drag| drag.cur_fade_in)
                                                                                .unwrap_or(entry_fade_in) as f64;
                                                                            format!(
                                                                                "width:{:.2}%",
                                                                                (fade / (end - start).max(0.01) * 100.0).clamp(0.0, 100.0),
                                                                            )
                                                                        };
                                                                        let fade_out_style = move || {
                                                                            let drag = live();
                                                                            let (start, end) = drag
                                                                                .as_ref()
                                                                                .map(|drag| (drag.cur_in, drag.cur_out))
                                                                                .unwrap_or((entry_in, entry_out));
                                                                            let fade = drag
                                                                                .as_ref()
                                                                                .map(|drag| drag.cur_fade_out)
                                                                                .unwrap_or(entry_fade_out) as f64;
                                                                            format!(
                                                                                "width:{:.2}%",
                                                                                (fade / (end - start).max(0.01) * 100.0).clamp(0.0, 100.0),
                                                                            )
                                                                        };
                                                                        let label = entry
                                                                            .name
                                                                            .clone()
                                                                            .or_else(|| {
                                                                                entry.get("text").map(|text| {
                                                                                    let mut label: String = text.chars().take(42).collect();
                                                                                    if text.chars().count() > 42 {
                                                                                        label.push('…');
                                                                                    }
                                                                                    label
                                                                                })
                                                                            })
                                                                            .unwrap_or_else(|| track_label(entry.track).to_string());
                                                                        let title = format!(
                                                                            "{} · {:.2} s",
                                                                            track_label(entry.track),
                                                                            entry.duration(),
                                                                        );
                                                                        let clip_class = move || {
                                                                            if is_selected() {
                                                                                format!("{} selected", track_class(entry_data.track))
                                                                            } else {
                                                                                track_class(entry_data.track).to_string()
                                                                            }
                                                                        };
                                                                        let clip_style = move || {
                                                                            let (start, end) = live()
                                                                                .as_ref()
                                                                                .map(|drag| (drag.cur_in, drag.cur_out))
                                                                                .unwrap_or((entry_in, entry_out));
                                                                            format!(
                                                                                "left:{:.3}%;width:{:.3}%",
                                                                                start / span * 100.0,
                                                                                ((end - start) / span * 100.0).max(0.8),
                                                                            )
                                                                        };
                                                                        view! {
                                                                            <div
                                                                                class=clip_class
                                                                                style=clip_style
                                                                                title=title
                                                                                on:click=move |ev| ev.stop_propagation()
                                                                                on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                                                    begin_clip_drag(
                                                                                        &ev,
                                                                                        DragMode::Move,
                                                                                        index,
                                                                                        &entry_body,
                                                                                        &lane_body,
                                                                                        span,
                                                                                        clip_duration,
                                                                                        prev_end,
                                                                                        next_start,
                                                                                        edges_body.clone(),
                                                                                        clip_drag,
                                                                                        selected_entry,
                                                                                    );
                                                                                }
                                                                                on:pointermove=move |ev: web_sys::PointerEvent| {
                                                                                    let Some(mut drag) = clip_drag.get_untracked() else {
                                                                                        return;
                                                                                    };
                                                                                    if drag.index != index {
                                                                                        return;
                                                                                    }
                                                                                    if ev.buttons() & 1 == 0 {
                                                                                        clip_drag.set(None);
                                                                                        return;
                                                                                    }
                                                                                    if !drag.started {
                                                                                        let dx = (ev.client_x() as f64 - drag.start_x).abs();
                                                                                        let dy = (ev.client_y() as f64 - drag.start_y).abs();
                                                                                        if dx < 3.0 && dy < 3.0 {
                                                                                            return;
                                                                                        }
                                                                                        drag.started = true;
                                                                                    }
                                                                                    let dt = (ev.client_x() as f64 - drag.start_x)
                                                                                        / drag.track_width
                                                                                        * drag.span;
                                                                                    let snapping = snap_enabled.get_untracked() && !ev.alt_key();
                                                                                    let threshold = 10.0 / drag.track_width * drag.span;
                                                                                    apply_drag(&mut drag, dt, snapping, threshold);
                                                                                    clip_drag.set(Some(drag));
                                                                                }
                                                                                on:pointerup=move |ev: web_sys::PointerEvent| {
                                                                                    ev.stop_propagation();
                                                                                    let Some(drag) = clip_drag.get_untracked() else {
                                                                                        return;
                                                                                    };
                                                                                    if drag.index != index {
                                                                                        return;
                                                                                    }
                                                                                    clip_drag.set(None);
                                                                                    let changed = (drag.cur_in - drag.orig_in).abs() > 0.005
                                                                                        || (drag.cur_out - drag.orig_out).abs() > 0.005
                                                                                        || (drag.cur_fade_in - drag.orig_fade_in).abs() > 0.005
                                                                                        || (drag.cur_fade_out - drag.orig_fade_out).abs() > 0.005;
                                                                                    if !changed {
                                                                                        return;
                                                                                    }
                                                                                    let Some(data) = open_project.get_untracked() else {
                                                                                        return;
                                                                                    };
                                                                                    project_busy.set(true);
                                                                                    spawn_local(async move {
                                                                                        match bridge::update_project_entry(
                                                                                            data.path,
                                                                                            drag.index,
                                                                                            Some(drag.cur_in),
                                                                                            Some(drag.cur_out),
                                                                                            Some(drag.lane.clone()),
                                                                                            Some(drag.gain),
                                                                                            Some(drag.cur_fade_in),
                                                                                            Some(drag.cur_fade_out),
                                                                                        )
                                                                                        .await
                                                                                        {
                                                                                            Ok(data) => {
                                                                                                apply_project(data);
                                                                                                selected_entry.set(Some(drag.index));
                                                                                            }
                                                                                            Err(err) => project_error.set(err),
                                                                                        }
                                                                                        project_busy.set(false);
                                                                                    });
                                                                                }
                                                                                on:pointercancel=move |_| {
                                                                                    if clip_drag.get_untracked().map(|drag| drag.index == index).unwrap_or(false) {
                                                                                        clip_drag.set(None);
                                                                                    }
                                                                                }
                                                                            >
                                                                                <span class="clip-fade in" style=fade_in_style></span>
                                                                                <span class="clip-fade out" style=fade_out_style></span>
                                                                                <span class="clip-type">{track_label(entry.track)}</span>
                                                                                <span class="clip-label">{label}</span>
                                                                                <span
                                                                                    class="clip-trim left"
                                                                                    on:click=move |ev| ev.stop_propagation()
                                                                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                                                        begin_clip_drag(
                                                                                            &ev,
                                                                                            DragMode::TrimStart,
                                                                                            index,
                                                                                            &entry_trim_left,
                                                                                            &lane_trim_left,
                                                                                            span,
                                                                                            clip_duration,
                                                                                            trim_start_lo,
                                                                                            trim_start_hi,
                                                                                            edges_trim_left.clone(),
                                                                                            clip_drag,
                                                                                            selected_entry,
                                                                                        );
                                                                                    }
                                                                                ></span>
                                                                                <span
                                                                                    class="clip-trim right"
                                                                                    on:click=move |ev| ev.stop_propagation()
                                                                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                                                        begin_clip_drag(
                                                                                            &ev,
                                                                                            DragMode::TrimEnd,
                                                                                            index,
                                                                                            &entry_trim_right,
                                                                                            &lane_trim_right,
                                                                                            span,
                                                                                            clip_duration,
                                                                                            trim_end_lo,
                                                                                            trim_end_hi,
                                                                                            edges_trim_right.clone(),
                                                                                            clip_drag,
                                                                                            selected_entry,
                                                                                        );
                                                                                    }
                                                                                ></span>
                                                                                <span
                                                                                    class="clip-fade-handle left"
                                                                                    title="Fade in"
                                                                                    on:click=move |ev| ev.stop_propagation()
                                                                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                                                        begin_clip_drag(
                                                                                            &ev,
                                                                                            DragMode::FadeIn,
                                                                                            index,
                                                                                            &entry_fade_left,
                                                                                            &lane_fade_left,
                                                                                            span,
                                                                                            clip_duration,
                                                                                            0.0,
                                                                                            0.0,
                                                                                            edges_fade_left.clone(),
                                                                                            clip_drag,
                                                                                            selected_entry,
                                                                                        );
                                                                                    }
                                                                                ></span>
                                                                                <span
                                                                                    class="clip-fade-handle right"
                                                                                    title="Fade out"
                                                                                    on:click=move |ev| ev.stop_propagation()
                                                                                    on:pointerdown=move |ev: web_sys::PointerEvent| {
                                                                                        begin_clip_drag(
                                                                                            &ev,
                                                                                            DragMode::FadeOut,
                                                                                            index,
                                                                                            &entry_fade_right,
                                                                                            &lane_fade_right,
                                                                                            span,
                                                                                            clip_duration,
                                                                                            0.0,
                                                                                            0.0,
                                                                                            edges_fade_right.clone(),
                                                                                            clip_drag,
                                                                                            selected_entry,
                                                                                        );
                                                                                    }
                                                                                ></span>
                                                                            </div>
                                                                        }
                                                                    })
                                                                    .collect_view()}
                                                                <span
                                                                    class="lane-playhead"
                                                                    style=move || {
                                                                        format!(
                                                                            "left:{:.3}%",
                                                                            (playhead.get() / span * 100.0).clamp(0.0, 100.0),
                                                                        )
                                                                    }
                                                                ></span>
                                                            </div>
                                                        </div>
                                                    }
                                                })
                                                .collect_view()}
                                            </div>
                                        </div>
                                        {move || {
                                            let Some(data) = open_project.get() else {
                                                return ().into_any();
                                            };
                                            let Some(index) = selected_entry.get() else {
                                                return ().into_any();
                                            };
                                            let Some(entry) = data.project.entries.get(index).cloned() else {
                                                return ().into_any();
                                            };
                                            let lanes = data
                                                .project
                                                .lanes
                                                .iter()
                                                .map(|lane| (lane.id.clone(), lane.name.clone()))
                                                .collect::<Vec<_>>();
                                            let label = entry
                                                .name
                                                .clone()
                                                .or_else(|| {
                                                    entry.get("text").map(|text| {
                                                        let mut label: String = text.chars().take(36).collect();
                                                        if text.chars().count() > 36 {
                                                            label.push('…');
                                                        }
                                                        label
                                                    })
                                                })
                                                .unwrap_or_else(|| track_label(entry.track).to_string());
                                            let entry_in = entry.in_point;
                                            let entry_out = entry.out_point;
                                            let entry_gain = entry.gain;
                                            let entry_fade_in = entry.fade_in;
                                            let entry_fade_out = entry.fade_out;
                                            let entry_lane = entry.lane.clone().unwrap_or_default();
                                            let duration = entry.duration();
                                            view! {
                                                <div class="timeline-inspector">
                                                    <div class="inspector-title">
                                                        <span class="clip-type">{track_label(entry.track)}</span>
                                                        <strong>{label}</strong>
                                                        <span class="history-meta">{format!("{:.2} s", duration)}</span>
                                                    </div>
                                                    <label class="inspector-field">
                                                        <span>"Canal"</span>
                                                        <select
                                                            prop:value=entry_lane.clone()
                                                            on:change=move |ev| {
                                                                update_entry_action(
                                                                    index,
                                                                    None,
                                                                    None,
                                                                    Some(event_target_value(&ev)),
                                                                    None,
                                                                    None,
                                                                    None,
                                                                );
                                                            }
                                                        >
                                                            {lanes
                                                                .into_iter()
                                                                .map(|(id, name)| {
                                                                    let selected = entry_lane == id;
                                                                    view! {
                                                                        <option value=id selected=selected>{name}</option>
                                                                    }
                                                                })
                                                                .collect_view()}
                                                        </select>
                                                    </label>
                                                    <label class="inspector-field">
                                                        <span>"In"</span>
                                                        <input
                                                            type="number"
                                                            min="0"
                                                            step="0.01"
                                                            prop:value=format!("{entry_in:.2}")
                                                            on:change=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                                                    update_entry_action(index, Some(value), None, None, None, None, None);
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <label class="inspector-field">
                                                        <span>"Out"</span>
                                                        <input
                                                            type="number"
                                                            min="0"
                                                            step="0.01"
                                                            prop:value=format!("{entry_out:.2}")
                                                            on:change=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                                                    update_entry_action(index, None, Some(value), None, None, None, None);
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <label class="inspector-field">
                                                        <span>"Gain"</span>
                                                        <input
                                                            type="number"
                                                            min="0"
                                                            max="2"
                                                            step="0.05"
                                                            prop:value=format!("{entry_gain:.2}")
                                                            on:change=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<f32>() {
                                                                    update_entry_action(index, None, None, None, Some(value), None, None);
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <label class="inspector-field">
                                                        <span>"Fade in"</span>
                                                        <input
                                                            type="number"
                                                            min="0"
                                                            step="0.01"
                                                            prop:value=format!("{entry_fade_in:.2}")
                                                            on:change=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<f32>() {
                                                                    update_entry_action(index, None, None, None, None, Some(value), None);
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <label class="inspector-field">
                                                        <span>"Fade out"</span>
                                                        <input
                                                            type="number"
                                                            min="0"
                                                            step="0.01"
                                                            prop:value=format!("{entry_fade_out:.2}")
                                                            on:change=move |ev| {
                                                                if let Ok(value) = event_target_value(&ev).parse::<f32>() {
                                                                    update_entry_action(index, None, None, None, None, None, Some(value));
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <div class="inspector-actions">
                                                        <button
                                                            class="ghost-btn small"
                                                            disabled=move || project_busy.get()
                                                            on:click=move |_| {
                                                                let current = playhead.get_untracked();
                                                                let at = if current > entry_in + MIN_CLIP_SECONDS
                                                                    && current < entry_out - MIN_CLIP_SECONDS
                                                                {
                                                                    current
                                                                } else {
                                                                    (entry_in + entry_out) / 2.0
                                                                };
                                                                split_entry_action(index, at);
                                                            }
                                                        >
                                                            <Scissors size=13 />
                                                            "Dividir"
                                                        </button>
                                                        <button
                                                            class="ghost-btn small inspector-remove"
                                                            disabled=move || project_busy.get()
                                                            on:click=move |_| remove_entry_action(index)
                                                        >
                                                            <Trash size=13 />
                                                            "Quitar"
                                                        </button>
                                                    </div>
                                                </div>
                                            }
                                                .into_any()
                                        }}
                                        {move || {
                                            preview_src
                                                .get()
                                                .map(|src| {
                                                    view! {
                                                        <audio
                                                            class="timeline-audio"
                                                            node_ref=preview_audio
                                                            src=src
                                                            on:timeupdate=move |_| {
                                                                if let Some(audio) = preview_audio.get() {
                                                                    playhead.set(audio.current_time());
                                                                }
                                                            }
                                                            on:play=move |_| preview_playing.set(true)
                                                            on:pause=move |_| preview_playing.set(false)
                                                            on:ended=move |_| {
                                                                preview_playing.set(false);
                                                                playhead.set(project_duration);
                                                            }
                                                        ></audio>
                                                    }
                                                })
                                        }}
                                    </section>
                                </div>
                            </div>
                        }
                            .into_any()
                    } else {
                        view! {
                            <div class="projects-home">
                                <div class="projects-head">
                                    <div>
                                        <div class="eyebrow">"Proyectos"</div>
                                        <h1>"Timeline de audio"</h1>
                                        <p class="voice-sub">
                                            "Cada proyecto es un archivo PLF-A con su carpeta de Media."
                                        </p>
                                    </div>
                                    <button
                                        class="btn-primary"
                                        on:click=move |_| {
                                            project_error.set(String::new());
                                            new_project_open.set(true);
                                        }
                                    >
                                        "Nuevo proyecto"
                                    </button>
                                </div>
                                {move || {
                                    (!project_error.get().is_empty())
                                        .then(|| view! { <p class="form-error">{project_error.get()}</p> })
                                }}
                                {move || {
                                    let list = projects.get();
                                    if list.is_empty() {
                                        view! {
                                            <div class="projects-empty">
                                                <h2>"Aún no hay proyectos"</h2>
                                                <p>"Crea uno para empezar a montar audios en un timeline PLF-A."</p>
                                            </div>
                                        }
                                            .into_any()
                                    } else {
                                        view! {
                                            <div class="project-grid">
                                                {list
                                                    .into_iter()
                                                    .map(|summary| {
                                                        let open_path = summary.path.clone();
                                                        let reveal_path = summary.path.clone();
                                                        let delete_summary = summary.clone();
                                                        let error = summary.error.clone();
                                                        view! {
                                                            <div class="project-card">
                                                                <div class="project-card-head">
                                                                    <div>
                                                                        <h3>{summary.name.clone()}</h3>
                                                                        <span class="project-meta">
                                                                            {format!(
                                                                                "{:.1} s · {} canal{} · {} audio{}",
                                                                                summary.duration,
                                                                                summary.lanes,
                                                                                if summary.lanes == 1 { "" } else { "es" },
                                                                                summary.clips,
                                                                                if summary.clips == 1 { "" } else { "s" },
                                                                            )}
                                                                        </span>
                                                                        <span class="project-path">{summary.path.clone()}</span>
                                                                        {error
                                                                            .clone()
                                                                            .map(|error| view! { <span class="form-error">{error}</span> })}
                                                                    </div>
                                                                    <span class="history-meta">{summary.updated.clone()}</span>
                                                                </div>
                                                                <div class="project-card-actions">
                                                                    <button
                                                                        class="ghost-btn small"
                                                                        on:click=move |_| open_project_action(open_path.clone())
                                                                    >
                                                                        "Abrir"
                                                                    </button>
                                                                    <button
                                                                        class="icon-btn small"
                                                                        title="Revelar en Finder"
                                                                        on:click=move |_| {
                                                                            let path = reveal_path.clone();
                                                                            spawn_local(async move {
                                                                                if let Err(err) = bridge::reveal_project(path).await {
                                                                                    project_error.set(err);
                                                                                }
                                                                            });
                                                                        }
                                                                    >
                                                                        <Folder size=14 />
                                                                    </button>
                                                                    <button
                                                                        class="icon-btn small"
                                                                        title="Eliminar proyecto"
                                                                        on:click=move |_| arm_project_delete(delete_summary.clone())
                                                                    >
                                                                        <Trash size=14 />
                                                                    </button>
                                                                </div>
                                                            </div>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </div>
                                        }
                                            .into_any()
                                    }
                                }}
                            </div>
                        }
                            .into_any()
                    }
                }}
            </div>

            <div class="modal-backdrop" class:hidden=move || !new_project_open.get()>
                <div class="modal project-modal" role="dialog" aria-modal="true" aria-label="Nuevo proyecto">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Proyecto"</div>
                            <h2>"Nuevo proyecto"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| new_project_open.set(false)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        "Se creará una carpeta en ~/Documents/Lukuma Projects con el .plfa y su carpeta de assets."
                    </p>
                    <label class="field">
                        <span>"Nombre"</span>
                        <input
                            class="text-input"
                            type="text"
                            placeholder="Ej. Mi corto"
                            prop:value=move || new_project_name.get()
                            on:input=move |ev| new_project_name.set(event_target_value(&ev))
                        />
                    </label>
                    <label class="field">
                        <span>"Contexto " <em>"(inglés, opcional)"</em></span>
                        <textarea
                            class="text-input"
                            rows="2"
                            placeholder="A short audio story about..."
                            prop:value=move || new_project_context.get()
                            on:input=move |ev| new_project_context.set(event_target_value(&ev))
                        ></textarea>
                    </label>
                    {move || {
                        (!project_error.get().is_empty())
                            .then(|| view! { <p class="form-error">{project_error.get()}</p> })
                    }}
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| new_project_open.set(false)>
                            "Cancelar"
                        </button>
                        <button
                            class="btn-primary"
                            disabled=move || project_busy.get() || new_project_name.get().trim().is_empty()
                            on:click=create_project_action
                        >
                            {move || if project_busy.get() { "Creando…" } else { "Crear proyecto" }}
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || project_delete_target.get().is_none()>
                <div class="modal confirm-modal" role="dialog" aria-modal="true" aria-label="Eliminar proyecto">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Proyectos"</div>
                            <h2>
                                {move || {
                                    project_delete_target
                                        .get()
                                        .map(|project| format!("¿Eliminar «{}»?", project.name))
                                        .unwrap_or_default()
                                }}
                            </h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| project_delete_target.set(None)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        "Se borrará la carpeta del proyecto, el .plfa y sus assets. Esta acción no se puede deshacer."
                    </p>
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| project_delete_target.set(None)>
                            "Cancelar"
                        </button>
                        <button class="btn-danger" on:click=confirm_delete_project>
                            "Eliminar proyecto"
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || !project_generate_open.get()>
                <div class="modal project-modal" role="dialog" aria-modal="true" aria-label="Generar audio en el proyecto">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Proyecto"</div>
                            <h2>"Generar audio"</h2>
                        </div>
                        <button
                            class="icon-btn"
                            on:click=move |_| project_generate_open.set(false)
                        >
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        "El audio se guarda solo en la carpeta de este proyecto y aparece en Media; no se añade al historial global."
                    </p>
                    <label class="field">
                        <span>"Texto"</span>
                        <textarea
                            class="text-input"
                            rows="4"
                            placeholder="Escribe el texto que quieres generar…"
                            prop:value=move || project_gen_text.get()
                            on:input=move |ev| project_gen_text.set(event_target_value(&ev))
                        ></textarea>
                    </label>
                    <div class="project-gen-grid">
                        <label class="field">
                            <span>"Voz"</span>
                            <select
                                class="text-input"
                                prop:value=move || project_gen_voice.get().unwrap_or_default()
                                on:change=move |ev| {
                                    let value = event_target_value(&ev);
                                    project_gen_voice.set((!value.is_empty()).then_some(value));
                                }
                            >
                                <option value="">"Voz automática"</option>
                                {move || {
                                    voices
                                        .get()
                                        .into_iter()
                                        .map(|voice| {
                                            view! {
                                                <option value=voice.id.clone()>{voice.name.clone()}</option>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </select>
                        </label>
                        <label class="field">
                            <span>"Idioma"</span>
                            <select
                                class="text-input"
                                prop:value=move || project_gen_language.get()
                                on:change=move |ev| project_gen_language.set(event_target_value(&ev))
                            >
                                {LANGS
                                    .iter()
                                    .map(|(value, label)| {
                                        view! { <option value=*value>{*label}</option> }
                                    })
                                    .collect_view()}
                            </select>
                        </label>
                        <label class="field">
                            <span>"Pasos"</span>
                            <input
                                class="text-input"
                                type="number"
                                min="4"
                                max="64"
                                step="1"
                                prop:value=move || format!("{:.0}", project_gen_steps.get())
                                on:change=move |ev| {
                                    if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                        project_gen_steps.set(value.clamp(4.0, 64.0));
                                    }
                                }
                            />
                        </label>
                        <label class="field">
                            <span>"Guidance"</span>
                            <input
                                class="text-input"
                                type="number"
                                min="0"
                                max="4"
                                step="0.1"
                                prop:value=move || format!("{:.1}", project_gen_guidance.get())
                                on:change=move |ev| {
                                    if let Ok(value) = event_target_value(&ev).parse::<f64>() {
                                        project_gen_guidance.set(value.clamp(0.0, 4.0));
                                    }
                                }
                            />
                        </label>
                    </div>
                    {move || {
                        (!project_gen_error.get().is_empty())
                            .then(|| view! { <p class="form-error">{project_gen_error.get()}</p> })
                    }}
                    <div class="modal-actions">
                        <button
                            class="ghost-btn"
                            on:click=move |_| project_generate_open.set(false)
                        >
                            "Cancelar"
                        </button>
                        <button
                            class="btn-primary"
                            disabled=move || {
                                project_gen_busy.get() || project_gen_text.get().trim().is_empty()
                            }
                            on:click=project_generate_action
                        >
                            {move || {
                                if project_gen_busy.get() {
                                    "Generando…".to_string()
                                } else {
                                    "Generar en el proyecto".to_string()
                                }
                            }}
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || !project_history_picker_open.get()>
                <div class="modal history-picker" role="dialog" aria-modal="true" aria-label="Añadir del historial">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Media"</div>
                            <h2>"Añadir del historial"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| project_history_picker_open.set(false)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        "El audio se copiará a assets/ del proyecto para que sea autocontenido."
                    </p>
                    <div class="history-picker-list">
                        {move || {
                            let entries = history_entries.get();
                            if entries.is_empty() {
                                view! { <p class="side-note">"El historial global está vacío."</p> }
                                    .into_any()
                            } else {
                                entries
                                    .into_iter()
                                    .map(|entry| {
                                        let id = entry.id.clone();
                                        let date = if entry.created_label.is_empty() {
                                            history_date(&entry.created)
                                        } else {
                                            entry.created_label.clone()
                                        };
                                        view! {
                                            <button
                                                class="history-pick-item"
                                                disabled=move || project_busy.get()
                                                on:click=move |_| add_history_project_action(id.clone())
                                            >
                                                <span class="history-date">{date}</span>
                                                <span class="history-text">{entry.title.clone()}</span>
                                                <span class="history-meta">
                                                    {format!("{} · {:.1} s", entry.voice_name, entry.duration)}
                                                </span>
                                            </button>
                                        }
                                    })
                                    .collect_view()
                                    .into_any()
                            }
                        }}
                    </div>
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| project_history_picker_open.set(false)>
                            "Cerrar"
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || media_delete_target.get().is_none()>
                <div class="modal confirm-modal" role="dialog" aria-modal="true" aria-label="Eliminar de Media">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Media"</div>
                            <h2>"¿Eliminar este audio?"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| media_delete_target.set(None)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        {move || {
                            media_delete_target
                                .get()
                                .map(|(_, label)| format!("«{label}» dejará de estar en Media."))
                                .unwrap_or_default()
                        }}
                    </p>
                    <p class="modal-hint">
                        "Solo se puede borrar si no está colocado en el timeline."
                    </p>
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| media_delete_target.set(None)>
                            "Cancelar"
                        </button>
                        <button class="btn-danger" on:click=confirm_remove_media>
                            "Eliminar de Media"
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || !voice_modal_open.get()>
                <div class="modal voice-modal" role="dialog" aria-modal="true" aria-label="Nueva voz">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Nueva voz"</div>
                            <h2>
                                {move || match voice_draft_kind.get() {
                                    Some(VoiceKind::Cloned) => "Clonar una voz",
                                    Some(VoiceKind::Designed) => "Diseñar una voz",
                                    None => "¿Cómo quieres crearla?",
                                }}
                            </h2>
                        </div>
                        <button class="icon-btn" on:click=close_voice_modal>
                            <Close size=18 />
                        </button>
                    </div>

                    {move || match voice_draft_kind.get() {
                        None => {
                            view! {
                                <p class="modal-note">
                                    "Elige clonar una voz real o diseñar una voz sintética con atributos."
                                </p>
                                <div class="voice-kind-grid">
                                    <button
                                        class="voice-kind-option"
                                        on:click=move |_| {
                                            voice_draft_kind.set(Some(VoiceKind::Cloned));
                                            voice_error.set(String::new());
                                        }
                                    >
                                        <Mic size=22 />
                                        <span class="voice-kind-title">"Clonar una voz"</span>
                                        <span class="source-hint">
                                            "Usa una muestra de audio real, con consentimiento."
                                        </span>
                                    </button>
                                    <button
                                        class="voice-kind-option"
                                        on:click=move |_| {
                                            voice_draft_kind.set(Some(VoiceKind::Designed));
                                            voice_error.set(String::new());
                                        }
                                    >
                                        <Sparkles size=22 />
                                        <span class="voice-kind-title">"Diseñar una voz"</span>
                                        <span class="source-hint">
                                            "Crea una voz nueva con un preset o atributos."
                                        </span>
                                    </button>
                                </div>
                            }
                                .into_any()
                        }
                        Some(VoiceKind::Cloned) => {
                            view! {
                                <p class="modal-note">
                                    "Graba o importa una muestra limpia de 5–15 s, sin música ni ruido. Se recorta a 10 s y se transcribe automáticamente."
                                </p>

                                <div class="voice-source">
                                    {move || {
                                        if let Some(audio) = voice_audio_input.get() {
                                            view! {
                                                <div class="source-loaded">
                                                    <span class="source-icon"><Mic size=16 /></span>
                                                    <div class="source-copy">
                                                        <span class="source-name">{audio.filename}</span>
                                                        <span class="source-meta">"Audio listo · se recortará a 10 s"</span>
                                                    </div>
                                                    <button
                                                        class="icon-btn small"
                                                        title="Quitar audio"
                                                        on:click=move |_| voice_audio_input.set(None)
                                                    >
                                                        <Close size=14 />
                                                    </button>
                                                </div>
                                            }
                                                .into_any()
                                        } else {
                                            view! {
                                                <div class="source-options">
                                                    <label class="source-option">
                                                        <Upload size=18 />
                                                        <span>"Importar audio"</span>
                                                        <span class="source-hint">"WAV, MP3, M4A, FLAC"</span>
                                                        <input
                                                            type="file"
                                                            class="file-input"
                                                            accept="audio/*,.wav,.mp3,.m4a,.aac,.flac,.ogg,.aiff"
                                                            on:change=handle_voice_file
                                                        />
                                                    </label>
                                                    <button
                                                        class=move || if voice_recording.get() { "source-option recording" } else { "source-option" }
                                                        on:click=toggle_recording
                                                    >
                                                        {move || {
                                                            if voice_recording.get() {
                                                                view! { <Stop size=18 /> }.into_any()
                                                            } else {
                                                                view! { <Mic size=18 /> }.into_any()
                                                            }
                                                        }}
                                                        <span>
                                                            {move || if voice_recording.get() { "Detener grabación" } else { "Grabar ahora" }}
                                                        </span>
                                                        <span class="source-hint">
                                                            {move || if voice_recording.get() { "Habla con claridad…" } else { "Usa el micrófono" }}
                                                        </span>
                                                    </button>
                                                </div>
                                            }
                                                .into_any()
                                        }
                                    }}
                                </div>

                                <div class="field-grid">
                                    <label class="field">
                                        <span>"Nombre"</span>
                                        <input
                                            class="text-input"
                                            type="text"
                                            placeholder="Ej. Paulina"
                                            prop:value=move || voice_name.get()
                                            on:input=move |ev| voice_name.set(event_target_value(&ev))
                                        />
                                    </label>
                                    <label class="field">
                                        <span>"Idioma"</span>
                                        <select
                                            class="text-input"
                                            prop:value=move || voice_language.get()
                                            on:change=move |ev| voice_language.set(event_target_value(&ev))
                                        >
                                            {LANGS
                                                .iter()
                                                .filter(|(code, _)| *code != "auto")
                                                .map(|(code, label)| view! { <option value=*code>{*label}</option> })
                                                .collect_view()}
                                        </select>
                                    </label>
                                </div>

                                <label class="field">
                                    <span>"Transcripción de referencia " <em>"(opcional)"</em></span>
                                    <textarea
                                        class="text-input"
                                        rows="2"
                                        placeholder="Déjalo vacío para transcribir automáticamente con ASR."
                                        prop:value=move || voice_ref_text.get()
                                        on:input=move |ev| voice_ref_text.set(event_target_value(&ev))
                                    ></textarea>
                                </label>

                                <label class="consent-row">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || voice_consent.get()
                                        on:change=move |ev| voice_consent.set(event_target_checked(&ev))
                                    />
                                    <span>
                                        "Confirmo que tengo permiso de la persona para clonar su voz y que no la usaré para suplantarla."
                                    </span>
                                </label>

                                <p class="modal-hint">
                                    {move || {
                                        if asr_ready() {
                                            "La transcripción automática está instalada y funciona offline."
                                                .to_string()
                                        } else {
                                            "ASR no instalado: escribe la transcripción de referencia o instálalo en Ajustes → Transcripción."
                                                .to_string()
                                        }
                                    }}
                                </p>
                            }
                                .into_any()
                        }
                        Some(VoiceKind::Designed) => {
                            view! {
                                <p class="modal-note">
                                    "Diseña una voz nueva a partir de atributos. No necesita audio de referencia y se guarda en tu biblioteca."
                                </p>

                                <div class="field-grid">
                                    <label class="field">
                                        <span>"Nombre"</span>
                                        <input
                                            class="text-input"
                                            type="text"
                                            placeholder="Ej. Ana"
                                            prop:value=move || voice_name.get()
                                            on:input=move |ev| voice_name.set(event_target_value(&ev))
                                        />
                                    </label>
                                    <label class="field">
                                        <span>"Idioma"</span>
                                        <select
                                            class="text-input"
                                            prop:value=move || voice_language.get()
                                            on:change=move |ev| voice_language.set(event_target_value(&ev))
                                        >
                                            {LANGS
                                                .iter()
                                                .filter(|(code, _)| *code != "auto")
                                                .map(|(code, label)| view! { <option value=*code>{*label}</option> })
                                                .collect_view()}
                                        </select>
                                    </label>
                                </div>

                                <label class="field">
                                    <span>"Preset"</span>
                                    <select
                                        class="text-input"
                                        prop:value=move || voice_preset.get()
                                        on:change=move |ev| {
                                            let value = event_target_value(&ev);
                                            if let Some((_, instruct)) = PRESETS
                                                .iter()
                                                .find(|(label, _)| *label == value)
                                            {
                                                voice_instruct.set(instruct.to_string());
                                            }
                                            voice_preset.set(value);
                                        }
                                    >
                                        {PRESETS
                                            .iter()
                                            .filter(|(label, _)| *label != "Aleatoria")
                                            .map(|(label, _)| view! { <option value=*label>{*label}</option> })
                                            .collect_view()}
                                    </select>
                                </label>

                                <label class="field">
                                    <span>"Atributos de diseño"</span>
                                    <textarea
                                        class="text-input"
                                        rows="2"
                                        placeholder="female, young adult"
                                        prop:value=move || voice_instruct.get()
                                        on:input=move |ev| voice_instruct.set(event_target_value(&ev))
                                    ></textarea>
                                </label>

                                <p class="modal-hint">
                                    "La voz diseñada se genera con estos atributos y aparece con el icono de diseño en la biblioteca."
                                </p>
                            }
                                .into_any()
                        }
                    }}

                    {move || {
                        (!voice_error.get().is_empty())
                            .then(|| view! { <p class="form-error">{voice_error.get()}</p> })
                    }}

                    <div class="modal-actions">
                        {move || {
                            voice_draft_kind
                                .get()
                                .is_some()
                                .then(|| {
                                    view! {
                                        <button
                                            class="ghost-btn"
                                            on:click=move |_| voice_draft_kind.set(None)
                                        >
                                            "Cambiar tipo"
                                        </button>
                                    }
                                })
                        }}
                        <button class="ghost-btn" on:click=close_voice_modal>
                            "Cancelar"
                        </button>
                        <button
                            class="btn-primary"
                            disabled=move || {
                                voice_busy.get()
                                    || voice_recording.get()
                                    || voice_draft_kind.get().is_none()
                            }
                            on:click=save_new_voice
                        >
                            {move || {
                                if voice_busy.get() {
                                    "Preparando voz…".to_string()
                                } else {
                                    match voice_draft_kind.get() {
                                        Some(VoiceKind::Designed) => "Crear voz diseñada".to_string(),
                                        Some(VoiceKind::Cloned) => "Crear voz clonada".to_string(),
                                        None => "Crear voz".to_string(),
                                    }
                                }
                            }}
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || delete_target.get().is_none()>
                <div class="modal confirm-modal" role="dialog" aria-modal="true" aria-label="Eliminar voz">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Eliminar voz"</div>
                            <h2>
                                {move || {
                                    delete_target
                                        .get()
                                        .map(|voice| format!("¿Eliminar «{}»?", voice.name))
                                        .unwrap_or_default()
                                }}
                            </h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| delete_target.set(None)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        "Se borrará el audio de referencia y sus datos locales. Las síntesis ya creadas no se modifican."
                    </p>
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| delete_target.set(None)>
                            "Cancelar"
                        </button>
                        <button class="btn-danger" on:click=confirm_delete_voice>
                            "Eliminar voz"
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || history_delete_target.get().is_none()>
                <div class="modal confirm-modal" role="dialog" aria-modal="true" aria-label="Eliminar audio">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Historial"</div>
                            <h2>"¿Eliminar este audio?"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| history_delete_target.set(None)>
                            <Close size=18 />
                        </button>
                    </div>
                    <p class="modal-note">
                        {move || {
                            history_delete_target
                                .get()
                                .map(|entry| {
                                    format!(
                                        "«{}» · {} · {:.1} s",
                                        entry.title, entry.voice_name, entry.duration
                                    )
                                })
                                .unwrap_or_default()
                        }}
                    </p>
                    <p class="modal-hint">
                        "Se borrará el WAV del historial. Tus voces guardadas no se modifican."
                    </p>
                    <div class="modal-actions">
                        <button class="ghost-btn" on:click=move |_| history_delete_target.set(None)>
                            "Cancelar"
                        </button>
                        <button class="btn-danger" on:click=confirm_delete_history>
                            "Eliminar audio"
                        </button>
                    </div>
                </div>
            </div>

            <div class="modal-backdrop" class:hidden=move || !settings_open.get()>
                <div class="modal" role="dialog" aria-modal="true" aria-label="Ajustes">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Ajustes"</div>
                            <h2>"Lukuma Voice Creator"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| settings_open.set(false)>
                            <Close size=18 />
                        </button>
                    </div>

                    <div class="settings-section">
                        <h3>"Modelos"</h3>
                        {move || {
                            app_state
                                .get()
                                .map(|state| {
                                    state
                                        .models
                                        .into_iter()
                                        .map(|model| {
                                            view! {
                                                <div class="model-row">
                                                    <div>
                                                        <span class="model-name">{model.name}</span>
                                                        <span class="model-meta">
                                                            {format!(
                                                                "{} · {} · MLX {}",
                                                                model.license,
                                                                format_bytes(model.size_bytes),
                                                                if model.id == ASR_ID { "8-bit" } else { "bf16" },
                                                            )}
                                                        </span>
                                                        <span class="model-path">
                                                            {model
                                                                .path
                                                                .clone()
                                                                .unwrap_or_else(|| "Sin ruta".to_string())}
                                                        </span>
                                                    </div>
                                                    <span class=format!("badge {}", model_badge(model.state))>
                                                        {model_label(model.state)}
                                                    </span>
                                                </div>
                                            }
                                        })
                                        .collect_view()
                                })
                        }}
                        <div class="settings-actions">
                            <button class="ghost-btn" on:click=open_models_dir>
                                "Abrir carpeta"
                            </button>
                            <button class="ghost-btn" on:click=reopen_onboarding>
                                "Reabrir onboarding"
                            </button>
                            <button class="ghost-btn" on:click=delete_model_action>
                                "Quitar modelo de voz"
                            </button>
                        </div>
                        <div class="settings-subhead">
                            <span>"Packs locales"</span>
                        </div>
                        <p class="settings-note">
                            "Importa una carpeta con los archivos oficiales del modelo. Se copia a Application Support y el motor se reinicia con ese pack."
                        </p>
                        <div class="settings-actions">
                            <button
                                class="ghost-btn"
                                disabled=move || pack_busy.get()
                                on:click=import_tts_pack_action
                            >
                                "Importar OmniVoice…"
                            </button>
                            <button
                                class="ghost-btn"
                                disabled=move || pack_busy.get()
                                on:click=import_asr_pack_action
                            >
                                "Importar ASR…"
                            </button>
                        </div>
                        {move || {
                            (!pack_status.get().is_empty())
                                .then(|| view! { <p class="settings-note">{pack_status.get()}</p> })
                        }}
                        <div class="settings-subhead">
                            <span>"Transcripción automática (ASR)"</span>
                            <span class=move || {
                                format!(
                                    "badge {}",
                                    asr_model().map(|model| model_badge(model.state)).unwrap_or("muted"),
                                )
                            }>
                                {move || asr_model().map(|model| model_label(model.state)).unwrap_or("—")}
                            </span>
                        </div>
                        {move || {
                            if asr_busy.get() {
                                let value = asr_progress.get();
                                view! {
                                    <div class="download-progress">
                                        <div class="progress-meta">
                                            <span>
                                                {if value.file.is_empty() {
                                                    "Preparando descarga…".to_string()
                                                } else {
                                                    value.file.clone()
                                                }}
                                            </span>
                                            <span>{format!("{:.0}%", value.percent)}</span>
                                        </div>
                                        <div class="progress-track">
                                            <div
                                                class="progress-fill"
                                                style=format!("width:{:.1}%", value.percent)
                                            ></div>
                                        </div>
                                        <div class="progress-meta">
                                            <span>
                                                {format!(
                                                    "{} de {}",
                                                    format_bytes(value.downloaded_bytes),
                                                    format_bytes(value.total_bytes),
                                                )}
                                            </span>
                                            <span>{value.status.clone()}</span>
                                        </div>
                                    </div>
                                }
                                    .into_any()
                            } else if asr_installed() {
                                view! {
                                    <div class="settings-actions">
                                        <button class="ghost-btn" on:click=delete_asr_action>
                                            "Quitar ASR"
                                        </button>
                                    </div>
                                }
                                    .into_any()
                            } else if asr_ready() {
                                view! {
                                    <p class="settings-note">
                                        "Usando el ASR del caché de HuggingFace. La transcripción funciona offline."
                                    </p>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div class="settings-actions">
                                        <button class="ghost-btn" on:click=install_asr_action>
                                            "Instalar ASR (~1 GB)"
                                        </button>
                                        <button class="ghost-btn" on:click=use_cached_asr_action>
                                            "Usar ASR en caché"
                                        </button>
                                    </div>
                                }
                                    .into_any()
                            }
                        }}
                        <p class="settings-note">
                            "Se usa al crear una voz sin transcripción de referencia. Con el ASR instalado, la transcripción funciona offline."
                        </p>
                    </div>

                    <div class="settings-section">
                        <h3>"Audio"</h3>
                        <div class="kv">
                            <span>"Carpeta de exportación"</span>
                            <span class="settings-path">
                                {move || {
                                    preferences
                                        .get()
                                        .export_dir
                                        .unwrap_or_else(|| "Descargas (predeterminado)".to_string())
                                }}
                            </span>
                        </div>
                        <div class="settings-actions">
                            <button class="ghost-btn" on:click=choose_export_dir_action>
                                "Elegir carpeta…"
                            </button>
                            <button class="ghost-btn" on:click=reset_export_dir_action>
                                "Usar Descargas"
                            </button>
                        </div>
                        <p class="settings-note">
                            "Los WAV se exportan a 24 kHz mono. Las mezclas de proyecto usan la misma carpeta."
                        </p>
                    </div>

                    <div class="settings-section">
                        <h3>"Apariencia"</h3>
                        <label class="field">
                            <span>"Tema"</span>
                            <select
                                class="text-input"
                                prop:value=move || preferences.get().theme
                                on:change=move |ev| change_theme_action(event_target_value(&ev))
                            >
                                <option value="dark">"Oscuro"</option>
                                <option value="light">"Claro (beta)"</option>
                            </select>
                        </label>
                        <p class="settings-note">
                            "El tema se guarda y se aplica al instante. El modo claro está en beta."
                        </p>
                    </div>

                    <div class="settings-section">
                        <h3>"Términos"</h3>
                        <div class="kv"><span>"Licencia"</span><span>"CC-BY-NC"</span></div>
                        <div class="kv">
                            <span>"Estado"</span>
                            <span>
                                {move || {
                                    app_state
                                        .get()
                                        .map(|state| if state.terms_accepted { "Aceptados" } else { "Pendientes" })
                                        .unwrap_or("—")
                                }}
                            </span>
                        </div>
                        <div class="kv">
                            <span>"Versión"</span>
                            <span>{move || app_state.get().map(|state| state.terms_version).unwrap_or_default()}</span>
                        </div>
                    </div>

                    <div class="settings-section">
                        <h3>"Motor"</h3>
                        <div class="kv">
                            <span>"Backend"</span>
                            <span>{move || format!("{} ({})", status.get().backend, status.get().device)}</span>
                        </div>
                        <div class="kv">
                            <span>"Engine pack"</span>
                            <span>
                                {move || {
                                    engine_pack_version
                                        .get()
                                        .unwrap_or_else(|| "No instalado".to_string())
                                }}
                            </span>
                        </div>
                        <div class="kv"><span>"Estado"</span><span>{status_label}</span></div>
                        <div class="kv">
                            <span>"CPU"</span>
                            <span>{move || format!("{:.0}%", metrics.get().cpu_percent)}</span>
                        </div>
                        <div class="kv">
                            <span>"GPU"</span>
                            <span>
                                {move || {
                                    metrics
                                        .get()
                                        .gpu_percent
                                        .map(|value| format!("{value:.0}%"))
                                        .unwrap_or_else(|| "—".to_string())
                                }}
                            </span>
                        </div>
                        <div class="kv">
                            <span>"RAM"</span>
                            <span>
                                {move || {
                                    let metrics = metrics.get();
                                    format!(
                                        "{:.1} / {:.1} GB ({:.0}%)",
                                        metrics.ram_used_bytes as f64 / 1_000_000_000.0,
                                        metrics.ram_total_bytes as f64 / 1_000_000_000.0,
                                        metrics.ram_percent,
                                    )
                                }}
                            </span>
                        </div>
                        <div class="kv">
                            <span>"Térmica"</span>
                            <span>
                                {move || {
                                    let state = metrics.get().thermal_state;
                                    if state.is_empty() { "—".to_string() } else { state }
                                }}
                            </span>
                        </div>
                        <div class="kv">
                            <span>"ETA"</span>
                            <span>
                                {move || {
                                    let calibration = calibration.get();
                                    if calibration.samples == 0 {
                                        format!("Sin calibrar · RTF {:.2}×", calibration.rtf)
                                    } else {
                                        format!(
                                            "RTF {:.2}× · {} medida{}",
                                            calibration.rtf,
                                            calibration.samples,
                                            if calibration.samples == 1 { "" } else { "s" },
                                        )
                                    }
                                }}
                            </span>
                        </div>
                        <div class="settings-actions">
                            <button
                                class="ghost-btn"
                                disabled=move || calibration_busy.get() || busy.get()
                                on:click=calibrate_eta_action
                            >
                                {move || {
                                    if calibration_busy.get() {
                                        "Calibrando ETA…"
                                    } else {
                                        "Calibrar ETA"
                                    }
                                }}
                            </button>
                            <button class="ghost-btn" on:click=restart_engine_action>
                                "Reiniciar motor"
                            </button>
                            <button class="ghost-btn" on:click=show_engine_logs>
                                "Ver logs"
                            </button>
                            <button class="ghost-btn" on:click=open_logs_action>
                                "Abrir logs"
                            </button>
                            <button
                                class="ghost-btn"
                                disabled=move || engine_pack_busy.get() || busy.get()
                                on:click=update_engine_pack_action
                            >
                                {move || {
                                    if engine_pack_busy.get() {
                                        "Actualizando engine…"
                                    } else {
                                        "Instalar/actualizar engine pack…"
                                    }
                                }}
                            </button>
                            <button class="ghost-btn" on:click=test_engine_action>
                                "Probar motor"
                            </button>
                        </div>
                        <p class="settings-note">
                            "CPU, GPU y RAM en vivo. La presión térmica viene de macOS; la temperatura SMC requiere privilegios y no se consulta."
                        </p>
                        {move || {
                            (!engine_pack_status.get().is_empty())
                                .then(|| {
                                    view! { <p class="settings-note">{engine_pack_status.get()}</p> }
                                })
                        }}
                        {move || {
                            (!calibration_status.get().is_empty())
                                .then(|| {
                                    view! { <p class="settings-note">{calibration_status.get()}</p> }
                                })
                        }}
                        {move || {
                            diagnostic_audio
                                .get()
                                .map(|src| view! { <audio class="history-audio" controls autoplay src=src></audio> })
                        }}
                        {move || {
                            (!engine_logs_text.get().is_empty())
                                .then(|| {
                                    view! { <pre class="engine-logs">{engine_logs_text.get()}</pre> }
                                })
                        }}
                    </div>

                    <div class="settings-section">
                        <h3>"Legal"</h3>
                        <p class="legal">
                            "OmniVoice se distribuye con pesos CC-BY-NC: uso no comercial. "
                            "No se permite suplantación, fraude ni clonación sin consentimiento. "
                            "Debes aceptar estos términos antes de descargar el modelo."
                        </p>
                    </div>

                    <div class="modal-foot">
                        <span>{concat!("v", env!("CARGO_PKG_VERSION"), " · Alpha")}</span>
                        <button class="btn-secondary" on:click=move |_| settings_open.set(false)>
                            "Cerrar"
                        </button>
                    </div>
                </div>
            </div>
            </div>

            {move || {
                (!loaded.get())
                    .then(|| {
                        view! {
                            <div class="boot-screen">
                                <div class="boot-spinner"></div>
                                <p>"Cargando Lukuma…"</p>
                            </div>
                        }
                    })
            }}

            {move || {
                (loaded.get() && onboarding_visible())
                    .then(|| view! { <Onboarding app_state=app_state /> })
            }}
        </div>
    }
}

#[component]
fn Onboarding(app_state: RwSignal<Option<AppState>>) -> impl IntoView {
    let initial_accepted = app_state
        .get_untracked()
        .map(|state| state.terms_accepted)
        .unwrap_or(false);
    let initial_ready = app_state
        .get_untracked()
        .and_then(|state| state.models.first().map(|model| model.is_ready()))
        .unwrap_or(false);
    let start_step = if !initial_accepted {
        0
    } else if initial_ready {
        3
    } else {
        2
    };

    let step = RwSignal::new(start_step);
    let accept_license = RwSignal::new(initial_accepted);
    let accept_ethics = RwSignal::new(initial_accepted);
    let accept_consent = RwSignal::new(initial_accepted);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let progress = RwSignal::new(DownloadProgress::default());

    let poll_active = RwSignal::new(true);
    let poll = Interval::new(700, move || {
        if !poll_active.get_untracked() {
            return;
        }
        spawn_local(async move {
            if let Some(value) = bridge::download_progress().await {
                progress.set(value);
            }
        });
    });
    poll.forget();
    on_cleanup(move || poll_active.set(false));

    let model = move || {
        app_state
            .get()
            .and_then(|state| state.models.first().cloned())
    };
    let ready = move || model().map(|value| value.is_ready()).unwrap_or(false);
    let can_accept = move || accept_license.get() && accept_ethics.get() && accept_consent.get();

    let accept_terms = move |_| {
        if !can_accept() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match bridge::accept_terms(TERMS_VERSION).await {
                Ok(state) => {
                    app_state.set(Some(state));
                    step.set(2);
                }
                Err(err) => error.set(err),
            }
            busy.set(false);
        });
    };

    let use_cached = move |_| {
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match bridge::use_cached_model().await {
                Ok(state) => app_state.set(Some(state)),
                Err(err) => error.set(err),
            }
            busy.set(false);
        });
    };

    let download = move |_| {
        busy.set(true);
        error.set(String::new());
        progress.set(DownloadProgress {
            active: true,
            status: "starting".to_string(),
            ..DownloadProgress::default()
        });
        spawn_local(async move {
            match bridge::download_model().await {
                Ok(state) => app_state.set(Some(state)),
                Err(err) => error.set(err),
            }
            busy.set(false);
        });
    };

    let finish = move |_| {
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match bridge::complete_onboarding().await {
                Ok(state) => {
                    app_state.set(Some(state));
                    let _ = bridge::start_engine().await;
                }
                Err(err) => error.set(err),
            }
            busy.set(false);
        });
    };

    view! {
        <div class="onboarding">
            <div class="onboarding-top">
                <div class="brand onboarding-brand">
                    <div class="brand-mark"><Mic size=19 /></div>
                    <div class="brand-text">
                        <span class="brand-name">"Lukuma"</span>
                        <span class="brand-sub">"Voice Creator"</span>
                    </div>
                </div>
                <div class="onboarding-steps">
                    {(0..4)
                        .map(|index| {
                            view! {
                                <span class=move || {
                                    if step.get() >= index { "onb-dot done" } else { "onb-dot" }
                                }></span>
                            }
                        })
                        .collect_view()}
                </div>
            </div>

            <div class="onboarding-card">
                <div class="onb-step" class:hidden=move || step.get() != 0>
                    <div class="eyebrow">"Bienvenido"</div>
                    <h1>"Tu voz. Tu Mac. Sin nube."</h1>
                    <p class="onb-lead">
                        "Clona y diseña voces con OmniVoice. Todo ocurre en tu Mac: "
                        "ni las referencias ni el audio generado salen de aquí."
                    </p>
                    <div class="feature-grid">
                        <div class="feature">
                            <Mic size=17 />
                            <strong>"Clona en segundos"</strong>
                            <span>"3–10 s de referencia"</span>
                        </div>
                        <div class="feature">
                            <Sliders size=17 />
                            <strong>"Control preciso"</strong>
                            <span>"Velocidad, pasos y más"</span>
                        </div>
                        <div class="feature">
                            <Folder size=17 />
                            <strong>"Todo local"</strong>
                            <span>"Sin cuentas ni telemetría"</span>
                        </div>
                    </div>
                    <div class="onb-actions end">
                        <button class="btn-primary" on:click=move |_| step.set(1)>
                            "Comenzar"
                        </button>
                    </div>
                </div>

                <div class="onb-step" class:hidden=move || step.get() != 1>
                    <div class="eyebrow">"Paso 1 de 3"</div>
                    <h1>"Términos y consentimiento"</h1>
                    <p class="onb-lead">
                        "OmniVoice es muy capaz. Úsalo solo con voces propias o con permiso
                        explícito, y respeta la licencia del modelo."
                    </p>
                    <div class="license-card">
                        <span class="license-tag">"CC-BY-NC"</span>
                        <p>
                            "Los pesos de OmniVoice son CC-BY-NC: uso no comercial. "
                            "El código de esta app es Apache-2.0. El modelo se descarga aparte."
                        </p>
                    </div>
                    <label class="check-row">
                        <input
                            type="checkbox"
                            prop:checked=move || accept_license.get()
                            on:change=move |ev| accept_license.set(event_target_checked(&ev))
                        />
                        <span>"He leído y acepto la licencia CC-BY-NC (uso no comercial)."</span>
                    </label>
                    <label class="check-row">
                        <input
                            type="checkbox"
                            prop:checked=move || accept_ethics.get()
                            on:change=move |ev| accept_ethics.set(event_target_checked(&ev))
                        />
                        <span>"No usaré la app para suplantación, fraude o engaño."</span>
                    </label>
                    <label class="check-row">
                        <input
                            type="checkbox"
                            prop:checked=move || accept_consent.get()
                            on:change=move |ev| accept_consent.set(event_target_checked(&ev))
                        />
                        <span>"Solo clonaré voces con permiso y consentimiento."</span>
                    </label>
                    <div class="onb-actions">
                        <button class="btn-secondary" on:click=move |_| step.set(0)>
                            "Volver"
                        </button>
                        <button
                            class="btn-primary"
                            disabled=move || !can_accept() || busy.get()
                            on:click=accept_terms
                        >
                            {move || if busy.get() { "Guardando…" } else { "Aceptar y continuar" }}
                        </button>
                    </div>
                </div>

                <div class="onb-step" class:hidden=move || step.get() != 2>
                    <div class="eyebrow">"Paso 2 de 3"</div>
                    <h1>"Instala el modelo de voz"</h1>
                    <p class="onb-lead">
                        "Se descarga una vez y luego funciona sin conexión. Si ya tienes "
                        "el modelo en el caché de HuggingFace, puedes reutilizarlo."
                    </p>

                    {move || {
                        model()
                            .map(|value| {
                                let state = value.state;
                                let badge = model_badge(state);
                                let label = model_label(state);
                                let path = value
                                    .path
                                    .clone()
                                    .unwrap_or_else(|| "Aún no instalado".to_string());
                                view! {
                                    <div class="model-card">
                                        <div class="model-card-head">
                                            <div>
                                                <strong>{value.name.clone()}</strong>
                                                <p>"MLX bf16 · Apple Silicon"</p>
                                            </div>
                                            <span class=format!("badge {badge}")>{label}</span>
                                        </div>
                                        <div class="kv"><span>"Licencia"</span><span>"CC-BY-NC"</span></div>
                                        <div class="kv">
                                            <span>"Tamaño"</span>
                                            <span>{format_bytes(value.size_bytes)}</span>
                                        </div>
                                        <div class="kv">
                                            <span>"Ruta"</span>
                                            <span class="mono">{path}</span>
                                        </div>
                                        <div class="model-actions">
                                            {match state {
                                                ModelState::Missing => {
                                                    view! {
                                                        <button
                                                            class="btn-primary"
                                                            disabled=move || busy.get()
                                                            on:click=download
                                                        >
                                                            "Descargar modelo (~1.6 GB)"
                                                        </button>
                                                    }
                                                        .into_any()
                                                }
                                                ModelState::Cached => {
                                                    view! {
                                                        <button
                                                            class="btn-secondary"
                                                            disabled=move || busy.get()
                                                            on:click=use_cached
                                                        >
                                                            "Usar este modelo"
                                                        </button>
                                                    }
                                                        .into_any()
                                                }
                                                _ => {
                                                    view! { <span class="model-ready">"Modelo listo para usar."</span> }
                                                        .into_any()
                                                }
                                            }}
                                        </div>
                                    </div>
                                }
                            })
                    }}

                    {move || {
                        let value = progress.get();
                        (value.active || value.status == "done" || value.status == "error")
                            .then(|| {
                                view! {
                                    <div class="download-progress">
                                        <div class="progress-meta">
                                            <span>{if value.file.is_empty() { "Preparando descarga…".to_string() } else { value.file.clone() }}</span>
                                            <span>{format!("{:.0}%", value.percent)}</span>
                                        </div>
                                        <div class="progress-track">
                                            <div class="progress-fill" style=format!("width:{:.1}%", value.percent)></div>
                                        </div>
                                        <div class="progress-meta">
                                            <span>{format!("{} de {}", format_bytes(value.downloaded_bytes), format_bytes(value.total_bytes))}</span>
                                            <span>{value.status.clone()}</span>
                                        </div>
                                    </div>
                                }
                            })
                    }}

                    <p class="engine-note">
                        "Al terminar el onboarding, el motor MLX se iniciará "
                        "automáticamente y cargará este modelo una sola vez."
                    </p>

                    <div class="onb-actions">
                        <button class="btn-secondary" on:click=move |_| step.set(1)>
                            "Volver"
                        </button>
                        <button
                            class="btn-primary"
                            disabled=move || !ready() || busy.get()
                            on:click=move |_| step.set(3)
                        >
                            "Continuar"
                        </button>
                    </div>
                </div>

                <div class="onb-step" class:hidden=move || step.get() != 3>
                    <div class="eyebrow">"Paso 3 de 3"</div>
                    <h1>"Todo listo."</h1>
                    <p class="onb-lead">
                        "El modelo está preparado. Puedes editar el texto, ajustar los "
                        "parámetros y sintetizar en local."
                    </p>
                    <div class="summary-card">
                        <div class="kv"><span>"Modelo"</span><span>"OmniVoice · MLX"</span></div>
                        <div class="kv">
                            <span>"Términos"</span>
                            <span>{format!("Aceptados · v{TERMS_VERSION}")}</span>
                        </div>
                        <div class="kv">
                            <span>"Ruta"</span>
                            <span class="mono">
                                {move || {
                                    model()
                                        .and_then(|value| value.path)
                                        .unwrap_or_else(|| "Modelo en caché".to_string())
                                }}
                            </span>
                        </div>
                    </div>
                    <div class="onb-actions end">
                        <button
                            class="btn-primary"
                            disabled=move || busy.get() || !ready()
                            on:click=finish
                        >
                            {move || if busy.get() { "Abriendo…" } else { "Abrir Lukuma Voice Creator" }}
                        </button>
                    </div>
                </div>

                {move || {
                    (!error.get().is_empty()).then(|| view! { <p class="onb-error">{error.get()}</p> })
                }}
            </div>

            <p class="onb-foot">
                "Local, privado y sin telemetría · OmniVoice requiere aceptar CC-BY-NC"
            </p>
        </div>
    }
}

#[component]
fn Metric(
    label: &'static str,
    display: String,
    percent: f32,
    color: &'static str,
) -> impl IntoView {
    let width = percent.clamp(0.0, 100.0);
    view! {
        <div class="metric">
            <div class="metric-top">
                <span>{label}</span>
                <span>{display}</span>
            </div>
            <div class="metric-track">
                <div class="metric-fill" style=format!("width:{width:.1}%; background:{color}")></div>
            </div>
        </div>
    }
}

#[component]
fn ParamSlider(
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
    value: RwSignal<f64>,
    #[prop(default = 2)] decimals: usize,
    #[prop(default = "")] suffix: &'static str,
    #[prop(default = "")] hint: &'static str,
) -> impl IntoView {
    let apply = move |raw: String| {
        if let Ok(parsed) = raw.parse::<f64>() {
            value.set(parsed.clamp(min, max));
        }
    };

    view! {
        <div class="param">
            <div class="param-head">
                <span>{label}</span>
                <span class="param-value">{move || format!("{:.*}{}", decimals, value.get(), suffix)}</span>
            </div>
            <div class="param-row">
                <input
                    class="range"
                    type="range"
                    min=min.to_string()
                    max=max.to_string()
                    step=step.to_string()
                    prop:value=move || value.get().to_string()
                    on:input=move |ev| apply(event_target_value(&ev))
                />
                <input
                    class="num"
                    type="number"
                    min=min.to_string()
                    max=max.to_string()
                    step=step.to_string()
                    prop:value=move || format!("{:.*}", decimals, value.get())
                    on:change=move |ev| apply(event_target_value(&ev))
                />
            </div>
            {(!hint.is_empty()).then(|| view! { <p class="param-hint">{hint}</p> })}
        </div>
    }
}
