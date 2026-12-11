use std::cell::RefCell;

use lukuma_core::{
    AppState, Calibration, CreateDesignedVoiceRequest, CreateVoiceRequest, DownloadProgress,
    EngineStatus, HistoryEntry, ModelState, PlfaProject, Preferences, ProjectData, ProjectSummary,
    SynthMeta, SynthRequest, SynthResult, SystemMetrics, VoiceKind, VoiceProfile, ASR_ID,
};
use serde::de::DeserializeOwned;
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(inline_js = r#"
export function invoke_cmd(cmd, args) {
  if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
    return window.__TAURI_INTERNALS__.invoke(cmd, args ?? {});
  }
  return Promise.resolve(null);
}

function bytesToBase64(bytes) {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export async function file_to_audio(file) {
  const buffer = await file.arrayBuffer();
  return { audio_b64: bytesToBase64(new Uint8Array(buffer)), filename: file.name };
}

let activeRecording = null;

export async function start_recording() {
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
    throw new Error("La grabación no está disponible en este entorno.");
  }
  const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
  const chunks = [];
  const recorder = new MediaRecorder(stream);
  recorder.ondataavailable = (event) => {
    if (event.data && event.data.size > 0) chunks.push(event.data);
  };
  recorder.start();
  activeRecording = { recorder, chunks, stream };
  return true;
}

export async function stop_recording() {
  if (!activeRecording) throw new Error("No hay una grabación activa.");
  const current = activeRecording;
  activeRecording = null;
  const blob = await new Promise((resolve, reject) => {
    current.recorder.onstop = () => {
      resolve(new Blob(current.chunks, { type: current.recorder.mimeType || "audio/webm" }));
    };
    current.recorder.onerror = (event) => {
      reject((event && event.error) || new Error("No pude grabar audio."));
    };
    current.recorder.stop();
  });
  current.stream.getTracks().forEach((track) => track.stop());

  const context = new (window.AudioContext || window.webkitAudioContext)();
  const decoded = await context.decodeAudioData(await blob.arrayBuffer());
  const channels = decoded.numberOfChannels;
  const length = decoded.length;
  const rate = decoded.sampleRate;
  const mono = new Float32Array(length);
  for (let channel = 0; channel < channels; channel += 1) {
    const data = decoded.getChannelData(channel);
    for (let i = 0; i < length; i += 1) mono[i] += data[i] / channels;
  }

  const wav = new ArrayBuffer(44 + length * 2);
  const view = new DataView(wav);
  const writeText = (offset, text) => {
    for (let i = 0; i < text.length; i += 1) view.setUint8(offset + i, text.charCodeAt(i));
  };
  writeText(0, "RIFF");
  view.setUint32(4, 36 + length * 2, true);
  writeText(8, "WAVE");
  writeText(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeText(36, "data");
  view.setUint32(40, length * 2, true);
  let offset = 44;
  for (let i = 0; i < length; i += 1) {
    const sample = Math.max(-1, Math.min(1, mono[i]));
    view.setInt16(offset, sample < 0 ? sample * 0x8000 : sample * 0x7fff, true);
    offset += 2;
  }
  context.close();
  return { audio_b64: bytesToBase64(new Uint8Array(wav)), filename: "grabacion.wav" };
}

export function cancel_recording() {
  if (!activeRecording) return;
  try { activeRecording.recorder.stop(); } catch (_) {}
  activeRecording.stream.getTracks().forEach((track) => track.stop());
  activeRecording = null;
}
"#)]
extern "C" {
    fn invoke_cmd(cmd: &str, args: JsValue) -> js_sys::Promise;
    #[wasm_bindgen(js_name = file_to_audio)]
    fn file_to_audio_js(file: web_sys::File) -> js_sys::Promise;
    #[wasm_bindgen(js_name = start_recording)]
    fn start_recording_js() -> js_sys::Promise;
    #[wasm_bindgen(js_name = stop_recording)]
    fn stop_recording_js() -> js_sys::Promise;
    #[wasm_bindgen(js_name = cancel_recording)]
    fn cancel_recording_js();
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct AudioInput {
    pub audio_b64: String,
    pub filename: String,
}

thread_local! {
    static MOCK_STATE: RefCell<AppState> = RefCell::new(AppState::mock_onboarding());
    static MOCK_PROGRESS: RefCell<DownloadProgress> = RefCell::new(DownloadProgress::default());
    static MOCK_VOICES: RefCell<Vec<VoiceProfile>> = RefCell::new(vec![
        VoiceProfile {
            id: "mock-voz-ejemplo".to_string(),
            kind: VoiceKind::Cloned,
            name: "Voz de ejemplo".to_string(),
            language: "es".to_string(),
            ref_text: "Hola, me llamo Paulina.".to_string(),
            path: Some("mock".to_string()),
            duration: 10.0,
            consent: true,
            created: "2026-12-10T00:00:00Z".to_string(),
            instruct: None,
            preset: None,
        },
        VoiceProfile {
            id: "mock-voz-disenada".to_string(),
            kind: VoiceKind::Designed,
            name: "Ana diseñada".to_string(),
            language: "es".to_string(),
            ref_text: String::new(),
            path: None,
            duration: 0.0,
            consent: false,
            created: "2026-12-09T00:00:00Z".to_string(),
            instruct: Some("female, young adult".to_string()),
            preset: Some("Mujer joven".to_string()),
        },
    ]);
    static MOCK_HISTORY: RefCell<Vec<HistoryEntry>> = RefCell::new(vec![
        HistoryEntry {
            id: "mock-h1".to_string(),
            created: "2026-12-10T14:36:00Z".to_string(),
            created_label: "10/12 09:36".to_string(),
            title: "Hola, esta es la voz de Paulina clonada desde la app".to_string(),
            text: "Hola, esta es la voz de Paulina clonada desde la app de Lukuma Voice Creator.".to_string(),
            voice_name: "Paulina".to_string(),
            voice_id: Some("mock-voz-ejemplo".to_string()),
            language: "es".to_string(),
            duration: 5.5,
            num_steps: 32,
            guidance_scale: 2.0,
            mode: "create".to_string(),
            path: "mock".to_string(),
            batch_id: None,
        },
        HistoryEntry {
            id: "mock-h2".to_string(),
            created: "2026-12-09T21:21:00Z".to_string(),
            created_label: "09/12 16:21".to_string(),
            title: "Esta es una voz diseñada por el modelo".to_string(),
            text: "Esta es una voz diseñada por el modelo.".to_string(),
            voice_name: "Diseñada · Mujer joven".to_string(),
            voice_id: None,
            language: "es".to_string(),
            duration: 2.3,
            num_steps: 32,
            guidance_scale: 2.0,
            mode: "design".to_string(),
            path: "mock".to_string(),
            batch_id: None,
        },
    ]);
}

fn to_args(value: serde_json::Value) -> Result<JsValue, String> {
    serde_wasm_bindgen::to_value(&value)
        .map_err(|err| format!("No pude serializar argumentos: {err}"))
}

async fn invoke_value(cmd: &str, args: JsValue) -> Result<Option<JsValue>, String> {
    let promise = invoke_cmd(cmd, args);
    match JsFuture::from(promise).await {
        Ok(value) if value.is_null() || value.is_undefined() => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(err) => Err(err
            .as_string()
            .unwrap_or_else(|| "La llamada a Tauri falló.".to_string())),
    }
}

async fn invoke_typed<T: DeserializeOwned>(cmd: &str, args: JsValue) -> Result<Option<T>, String> {
    match invoke_value(cmd, args).await? {
        Some(value) => serde_wasm_bindgen::from_value(value)
            .map(Some)
            .map_err(|err| format!("Respuesta inesperada de Tauri: {err}")),
        None => Ok(None),
    }
}

fn mock_update(update: impl FnOnce(&mut AppState)) -> AppState {
    MOCK_STATE.with(|state| {
        let mut state = state.borrow_mut();
        update(&mut state);
        state.clone()
    })
}

pub async fn engine_status() -> Option<EngineStatus> {
    invoke_typed("engine_status", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
}

pub async fn app_state() -> AppState {
    match invoke_typed::<AppState>("get_app_state", JsValue::UNDEFINED).await {
        Ok(Some(state)) => state,
        _ => MOCK_STATE.with(|state| state.borrow().clone()),
    }
}

pub async fn start_engine() -> Option<EngineStatus> {
    invoke_typed("start_engine", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
}

pub async fn restart_engine() -> Option<EngineStatus> {
    invoke_typed("restart_engine", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
}

pub async fn engine_logs() -> Option<String> {
    invoke_typed("engine_logs", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
}

pub async fn synthesize(
    request: SynthRequest,
    meta: Option<SynthMeta>,
) -> Result<SynthResult, String> {
    let args = to_args(json!({ "request": request, "meta": meta }))?;
    match invoke_typed::<SynthResult>("synthesize", args).await? {
        Some(result) => Ok(result),
        None => Err("La síntesis real solo está disponible en la app de escritorio.".to_string()),
    }
}

pub async fn get_calibration() -> Calibration {
    invoke_typed("get_calibration", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub async fn system_metrics() -> SystemMetrics {
    invoke_typed("system_metrics", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub async fn engine_pack_version() -> Option<String> {
    invoke_typed("engine_pack_version", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
}

pub async fn import_engine_pack(source: String) -> Result<EngineStatus, String> {
    let args = to_args(json!({ "source": source }))?;
    invoke_typed::<EngineStatus>("import_engine_pack", args)
        .await?
        .ok_or_else(|| "La actualización solo está disponible en la app de escritorio.".to_string())
}

pub async fn get_preferences() -> Preferences {
    invoke_typed("get_preferences", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub async fn update_preferences(
    export_dir: Option<String>,
    theme: Option<String>,
) -> Result<Preferences, String> {
    let args = to_args(json!({ "exportDir": export_dir, "theme": theme }))?;
    invoke_typed::<Preferences>("update_preferences", args)
        .await?
        .ok_or_else(|| "Los ajustes solo están disponibles en la app de escritorio.".to_string())
}

pub async fn pick_folder(prompt: String) -> Result<Option<String>, String> {
    let args = to_args(json!({ "prompt": prompt }))?;
    invoke_typed::<Option<String>>("pick_folder", args)
        .await
        .map(|value| value.flatten())
}

pub async fn open_logs_dir() -> Result<(), String> {
    invoke_value("open_logs_dir", JsValue::UNDEFINED)
        .await
        .map(|_| ())
}

pub async fn import_model_pack(kind: String, source: String) -> Result<AppState, String> {
    let args = to_args(json!({ "kind": kind, "source": source }))?;
    invoke_typed::<AppState>("import_model_pack", args)
        .await?
        .ok_or_else(|| "Los packs solo están disponibles en la app de escritorio.".to_string())
}

pub async fn calibrate_eta() -> Result<Calibration, String> {
    match invoke_typed::<Calibration>("calibrate_eta", JsValue::UNDEFINED).await? {
        Some(calibration) => Ok(calibration),
        None => Err("La calibración solo está disponible en la app de escritorio.".to_string()),
    }
}

#[allow(dead_code)]
pub async fn merge_segments(
    segments: Vec<String>,
    request: SynthRequest,
    meta: Option<SynthMeta>,
) -> Result<SynthResult, String> {
    let args = to_args(json!({
        "segments": segments,
        "request": request,
        "meta": meta,
    }))?;
    match invoke_typed::<SynthResult>("merge_segments", args).await? {
        Some(result) => Ok(result),
        None => Err("Unir segmentos solo está disponible en la app de escritorio.".to_string()),
    }
}

#[allow(dead_code)]
pub async fn export_wav(audio_b64: String, title: String) -> Result<String, String> {
    let args = to_args(json!({ "audioB64": audio_b64, "title": title }))?;
    match invoke_typed::<String>("export_wav", args).await? {
        Some(path) => Ok(path),
        None => Err("Exportar WAV solo está disponible en la app de escritorio.".to_string()),
    }
}

pub async fn list_history() -> Vec<HistoryEntry> {
    match invoke_typed::<Vec<HistoryEntry>>("list_history", JsValue::UNDEFINED).await {
        Ok(Some(entries)) => entries,
        Ok(None) => MOCK_HISTORY.with(|entries| entries.borrow().clone()),
        Err(_) => Vec::new(),
    }
}

pub async fn history_audio(id: String) -> Result<String, String> {
    let args = to_args(json!({ "id": id }))?;
    match invoke_typed::<String>("history_audio", args).await? {
        Some(audio) => Ok(audio),
        None => {
            Err("La reproducción real solo está disponible en la app de escritorio.".to_string())
        }
    }
}

pub async fn delete_history(id: String) -> Result<Vec<HistoryEntry>, String> {
    let args = to_args(json!({ "id": id }))?;
    match invoke_typed::<Vec<HistoryEntry>>("delete_history", args).await? {
        Some(entries) => Ok(entries),
        None => {
            let entries = MOCK_HISTORY.with(|history| {
                let mut history = history.borrow_mut();
                history.retain(|entry| entry.id != id);
                history.clone()
            });
            Ok(entries)
        }
    }
}

pub async fn reveal_history(id: String) -> Result<(), String> {
    let args = to_args(json!({ "id": id }))?;
    invoke_typed::<()>("reveal_history", args).await.map(|_| ())
}

pub async fn open_history_dir() -> Result<(), String> {
    invoke_value("open_history_dir", JsValue::UNDEFINED)
        .await
        .map(|_| ())
}

fn js_error(value: JsValue) -> String {
    let name = js_sys::Reflect::get(&value, &JsValue::from_str("name"))
        .ok()
        .and_then(|name| name.as_string());
    let message = value
        .as_string()
        .or_else(|| {
            js_sys::Reflect::get(&value, &JsValue::from_str("message"))
                .ok()
                .and_then(|message| message.as_string())
        })
        .unwrap_or_else(|| "La operación falló.".to_string());

    match name.as_deref() {
        Some("NotAllowedError") | Some("SecurityError") => {
            "Permiso de micrófono denegado. Actívalo en Ajustes del Sistema → Privacidad y seguridad → Micrófono."
                .to_string()
        }
        Some("NotFoundError") | Some("OverconstrainedError") => {
            "No encontré un micrófono. Conecta uno o importa un audio."
                .to_string()
        }
        Some("NotReadableError") | Some("AbortError") => {
            "El micrófono está en uso por otra app. Cierra esa app e inténtalo de nuevo."
                .to_string()
        }
        _ if message.to_lowercase().contains("invalid constraint") => {
            "No encontré un micrófono. Conecta uno o importa un audio.".to_string()
        }
        _ => message,
    }
}

async fn audio_from_promise(promise: js_sys::Promise) -> Result<AudioInput, String> {
    let value = JsFuture::from(promise).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(value).map_err(|err| format!("No pude leer el audio: {err}"))
}

pub async fn read_audio_file(file: web_sys::File) -> Result<AudioInput, String> {
    audio_from_promise(file_to_audio_js(file)).await
}

pub async fn start_recording() -> Result<(), String> {
    JsFuture::from(start_recording_js())
        .await
        .map(|_| ())
        .map_err(js_error)
}

pub async fn stop_recording() -> Result<AudioInput, String> {
    audio_from_promise(stop_recording_js()).await
}

pub fn cancel_recording() {
    cancel_recording_js();
}

pub async fn list_voices() -> Vec<VoiceProfile> {
    match invoke_typed::<Vec<VoiceProfile>>("list_voices", JsValue::UNDEFINED).await {
        Ok(Some(voices)) => voices,
        Ok(None) => MOCK_VOICES.with(|voices| voices.borrow().clone()),
        Err(_) => Vec::new(),
    }
}

pub async fn create_voice(request: CreateVoiceRequest) -> Result<VoiceProfile, String> {
    let args = to_args(json!({ "request": request }))?;
    match invoke_typed::<VoiceProfile>("create_voice", args).await? {
        Some(profile) => Ok(profile),
        None => {
            let profile = VoiceProfile {
                id: format!("mock-{}", js_sys::Date::now() as u64),
                kind: VoiceKind::Cloned,
                name: request.name,
                language: request.language,
                ref_text: if request.ref_text.trim().is_empty() {
                    "Transcripción automática (mock).".to_string()
                } else {
                    request.ref_text
                },
                path: Some("mock".to_string()),
                duration: 10.0,
                consent: true,
                created: "mock".to_string(),
                instruct: None,
                preset: None,
            };
            MOCK_VOICES.with(|voices| voices.borrow_mut().insert(0, profile.clone()));
            Ok(profile)
        }
    }
}

pub async fn create_designed_voice(
    request: CreateDesignedVoiceRequest,
) -> Result<VoiceProfile, String> {
    let args = to_args(json!({ "request": request }))?;
    match invoke_typed::<VoiceProfile>("create_designed_voice", args).await? {
        Some(profile) => Ok(profile),
        None => {
            let profile = VoiceProfile {
                id: format!("mock-{}", js_sys::Date::now() as u64),
                kind: VoiceKind::Designed,
                name: request.name,
                language: request.language,
                ref_text: String::new(),
                path: None,
                duration: 0.0,
                consent: false,
                created: "mock".to_string(),
                instruct: Some(request.instruct),
                preset: Some(request.preset),
            };
            MOCK_VOICES.with(|voices| voices.borrow_mut().insert(0, profile.clone()));
            Ok(profile)
        }
    }
}

pub async fn delete_voice(id: String) -> Result<Vec<VoiceProfile>, String> {
    let args = to_args(json!({ "id": id }))?;
    match invoke_typed::<Vec<VoiceProfile>>("delete_voice", args).await? {
        Some(voices) => Ok(voices),
        None => {
            let voices = MOCK_VOICES.with(|voices| {
                let mut voices = voices.borrow_mut();
                voices.retain(|voice| voice.id != id);
                voices.clone()
            });
            Ok(voices)
        }
    }
}

pub async fn voice_audio(id: String) -> Result<String, String> {
    let args = to_args(json!({ "id": id }))?;
    match invoke_typed::<String>("voice_audio", args).await? {
        Some(audio) => Ok(audio),
        None => Err("La muestra real solo está disponible en la app de escritorio.".to_string()),
    }
}

pub async fn accept_terms(version: &str) -> Result<AppState, String> {
    let args = to_args(json!({ "version": version }))?;
    match invoke_typed::<AppState>("accept_terms", args).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            state.terms_version = version.to_string();
            state.terms_accepted = true;
            state.terms_accepted_at = Some("mock".to_string());
        })),
    }
}

pub async fn use_cached_model() -> Result<AppState, String> {
    match invoke_typed::<AppState>("use_cached_model", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            if let Some(model) = state.models.first_mut() {
                model.state = ModelState::Cached;
                model.path = Some("Caché de HuggingFace (mock)".to_string());
                model.error = None;
            }
        })),
    }
}

pub async fn download_model() -> Result<AppState, String> {
    match invoke_typed::<AppState>("download_model", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => {
            MOCK_PROGRESS.with(|progress| {
                let mut progress = progress.borrow_mut();
                progress.active = false;
                progress.status = "done".to_string();
                progress.percent = 100.0;
            });
            Ok(mock_update(|state| {
                if let Some(model) = state.models.first_mut() {
                    model.state = ModelState::Installed;
                    model.path = Some("Modelo descargado (mock)".to_string());
                    model.error = None;
                }
            }))
        }
    }
}

pub async fn download_progress() -> Option<DownloadProgress> {
    invoke_typed("get_download_progress", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
        .or_else(|| Some(MOCK_PROGRESS.with(|progress| progress.borrow().clone())))
}

pub async fn complete_onboarding() -> Result<AppState, String> {
    match invoke_typed::<AppState>("complete_onboarding", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            state.onboarding_completed = true;
        })),
    }
}

pub async fn reset_onboarding() -> Result<AppState, String> {
    match invoke_typed::<AppState>("reset_onboarding", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            state.onboarding_completed = false;
            state.terms_accepted = false;
            state.terms_version.clear();
            state.terms_accepted_at = None;
        })),
    }
}

pub async fn delete_model() -> Result<AppState, String> {
    match invoke_typed::<AppState>("delete_model", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            if let Some(model) = state.models.first_mut() {
                model.state = ModelState::Missing;
                model.path = None;
            }
        })),
    }
}

pub async fn open_models_dir() -> Result<(), String> {
    invoke_value("open_models_dir", JsValue::UNDEFINED)
        .await
        .map(|_| ())
}

pub async fn use_cached_asr() -> Result<AppState, String> {
    match invoke_typed::<AppState>("use_cached_asr", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            if let Some(model) = state.models.iter_mut().find(|model| model.id == ASR_ID) {
                model.state = ModelState::Cached;
                model.path = Some("Caché de HuggingFace (mock)".to_string());
                model.error = None;
            }
        })),
    }
}

pub async fn download_asr() -> Result<AppState, String> {
    match invoke_typed::<AppState>("download_asr", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => {
            MOCK_PROGRESS.with(|progress| {
                let mut progress = progress.borrow_mut();
                progress.active = false;
                progress.status = "done".to_string();
                progress.percent = 100.0;
            });
            Ok(mock_update(|state| {
                if let Some(model) = state.models.iter_mut().find(|model| model.id == ASR_ID) {
                    model.state = ModelState::Installed;
                    model.path = Some("Modelo ASR descargado (mock)".to_string());
                    model.error = None;
                }
            }))
        }
    }
}

pub async fn delete_asr() -> Result<AppState, String> {
    match invoke_typed::<AppState>("delete_asr", JsValue::UNDEFINED).await? {
        Some(state) => Ok(state),
        None => Ok(mock_update(|state| {
            if let Some(model) = state.models.iter_mut().find(|model| model.id == ASR_ID) {
                model.state = ModelState::Missing;
                model.path = None;
            }
        })),
    }
}

pub async fn list_projects() -> Vec<ProjectSummary> {
    invoke_typed::<Vec<ProjectSummary>>("list_projects", JsValue::UNDEFINED)
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub async fn create_project(name: String, context: String) -> Result<ProjectData, String> {
    let args = to_args(json!({ "name": name, "context": context }))?;
    invoke_typed::<ProjectData>("create_project", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn open_project(path: String) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path }))?;
    invoke_typed::<ProjectData>("open_project", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

#[allow(dead_code)]
pub async fn save_project(path: String, project: PlfaProject) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "project": project }))?;
    invoke_typed::<ProjectData>("save_project", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn delete_project(path: String) -> Result<(), String> {
    let args = to_args(json!({ "path": path }))?;
    invoke_value("delete_project", args).await.map(|_| ())
}

pub async fn reveal_project(path: String) -> Result<(), String> {
    let args = to_args(json!({ "path": path }))?;
    invoke_value("reveal_project", args).await.map(|_| ())
}

pub async fn add_project_lane(path: String, name: String) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "name": name }))?;
    invoke_typed::<ProjectData>("add_project_lane", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn update_project_lane(
    path: String,
    lane_id: String,
    name: Option<String>,
    gain: Option<f32>,
    mute: Option<bool>,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "laneId": lane_id,
        "name": name,
        "gain": gain,
        "mute": mute,
    }))?;
    invoke_typed::<ProjectData>("update_project_lane", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn delete_project_lane(path: String, lane_id: String) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "laneId": lane_id }))?;
    invoke_typed::<ProjectData>("delete_project_lane", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn import_project_audio(
    path: String,
    filename: String,
    audio_b64: String,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "filename": filename,
        "audioB64": audio_b64,
    }))?;
    invoke_typed::<ProjectData>("import_project_audio", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn add_history_to_project(
    path: String,
    history_id: String,
) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "historyId": history_id }))?;
    invoke_typed::<ProjectData>("add_history_to_project", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn add_media_to_lane(
    path: String,
    clip_id: String,
    lane_id: String,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "clipId": clip_id,
        "laneId": lane_id,
    }))?;
    invoke_typed::<ProjectData>("add_media_to_lane", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn remove_project_media(path: String, clip_id: String) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "clipId": clip_id }))?;
    invoke_typed::<ProjectData>("remove_project_media", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn project_audio(path: String, clip_id: String) -> Result<String, String> {
    let args = to_args(json!({ "path": path, "clipId": clip_id }))?;
    invoke_typed::<String>("project_audio", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

#[allow(clippy::too_many_arguments)]
pub async fn update_project_entry(
    path: String,
    entry_index: usize,
    in_point: Option<f64>,
    out_point: Option<f64>,
    lane_id: Option<String>,
    gain: Option<f32>,
    fade_in: Option<f32>,
    fade_out: Option<f32>,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "entryIndex": entry_index,
        "inPoint": in_point,
        "outPoint": out_point,
        "laneId": lane_id,
        "gain": gain,
        "fadeIn": fade_in,
        "fadeOut": fade_out,
    }))?;
    invoke_typed::<ProjectData>("update_project_entry", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn split_project_entry(
    path: String,
    entry_index: usize,
    at: f64,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "entryIndex": entry_index,
        "at": at,
    }))?;
    invoke_typed::<ProjectData>("split_project_entry", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn remove_project_entry(path: String, entry_index: usize) -> Result<ProjectData, String> {
    let args = to_args(json!({ "path": path, "entryIndex": entry_index }))?;
    invoke_typed::<ProjectData>("remove_project_entry", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn preview_project(path: String) -> Result<String, String> {
    let args = to_args(json!({ "path": path }))?;
    invoke_typed::<String>("preview_project", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn generate_project_audio(
    path: String,
    request: SynthRequest,
    meta: SynthMeta,
) -> Result<ProjectData, String> {
    let args = to_args(json!({
        "path": path,
        "request": request,
        "meta": meta,
    }))?;
    invoke_typed::<ProjectData>("generate_project_audio", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}

pub async fn export_project_mix(path: String) -> Result<String, String> {
    let args = to_args(json!({ "path": path }))?;
    invoke_typed::<String>("export_project_mix", args)
        .await?
        .ok_or_else(|| "Los proyectos solo están disponibles en la app de escritorio.".to_string())
}
