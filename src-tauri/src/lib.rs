mod audio;
mod engine;
mod history;
mod models;
mod settings;
mod voices;

use std::sync::Mutex;

use base64::Engine as _;
use jimmkarri_core::{
    AppState, CreateDesignedVoiceRequest, CreateVoiceRequest, DownloadProgress, EngineStatus,
    HistoryEntry, SynthMeta, SynthRequest, SynthResult, VoiceProfile,
};
use tauri::{Manager, State};

#[derive(Default)]
struct DownloadInner {
    progress: Mutex<DownloadProgress>,
}

#[tauri::command]
fn engine_status(app: tauri::AppHandle, engine: State<'_, engine::EngineInner>) -> EngineStatus {
    engine::refresh(&app, &engine)
}

#[tauri::command]
fn start_engine(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<EngineStatus, String> {
    engine::start(&app, &engine)
}

#[tauri::command]
fn restart_engine(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<EngineStatus, String> {
    engine::restart(&app, &engine)
}

#[tauri::command]
fn engine_logs(app: tauri::AppHandle) -> Result<String, String> {
    engine::logs(&app)
}

#[tauri::command]
async fn synthesize(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    request: SynthRequest,
    meta: Option<SynthMeta>,
) -> Result<SynthResult, String> {
    engine::synthesize(&app, &engine, request, meta).await
}

#[tauri::command]
fn list_history(app: tauri::AppHandle) -> Result<Vec<HistoryEntry>, String> {
    history::list(&app)
}

#[tauri::command]
fn history_audio(app: tauri::AppHandle, id: String) -> Result<String, String> {
    history::audio(&app, &id)
}

#[tauri::command]
fn delete_history(app: tauri::AppHandle, id: String) -> Result<Vec<HistoryEntry>, String> {
    history::delete(&app, &id)
}

#[tauri::command]
fn reveal_history(app: tauri::AppHandle, id: String) -> Result<(), String> {
    history::reveal(&app, &id)
}

#[tauri::command]
fn open_history_dir(app: tauri::AppHandle) -> Result<(), String> {
    history::open_dir(&app)
}

#[tauri::command]
fn merge_segments(
    app: tauri::AppHandle,
    segments: Vec<String>,
    request: SynthRequest,
    meta: Option<SynthMeta>,
) -> Result<SynthResult, String> {
    let merged = audio::merge_wavs(&segments)?;
    let result = SynthResult {
        audio_b64: base64::engine::general_purpose::STANDARD.encode(&merged.wav),
        sample_rate: merged.sample_rate,
        duration: merged.duration,
        language: request.language.clone(),
        num_steps: request.num_steps,
    };
    if let Some(meta) = meta.as_ref() {
        if let Err(err) = history::save(&app, &request, Some(meta), &result) {
            log::warn!("No pude guardar el audio unido en el historial: {err}");
        }
    }
    Ok(result)
}

#[tauri::command]
fn export_wav(audio_b64: String, title: String) -> Result<String, String> {
    audio::export_wav(&audio_b64, &title).map(|path| path.display().to_string())
}

#[tauri::command]
fn list_voices(app: tauri::AppHandle) -> Result<Vec<VoiceProfile>, String> {
    voices::list(&app)
}

#[tauri::command]
async fn create_voice(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    request: CreateVoiceRequest,
) -> Result<VoiceProfile, String> {
    voices::create(&app, &engine, request).await
}

#[tauri::command]
fn create_designed_voice(
    app: tauri::AppHandle,
    request: CreateDesignedVoiceRequest,
) -> Result<VoiceProfile, String> {
    voices::create_designed(&app, request)
}

#[tauri::command]
fn delete_voice(app: tauri::AppHandle, id: String) -> Result<Vec<VoiceProfile>, String> {
    voices::delete(&app, &id)
}

#[tauri::command]
fn voice_audio(app: tauri::AppHandle, id: String) -> Result<String, String> {
    voices::audio(&app, &id)
}

#[tauri::command]
fn use_cached_asr(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<AppState, String> {
    let cached = models::find_cached_asr()
        .ok_or_else(|| "No encontré el modelo ASR en el caché de HuggingFace.".to_string())?;
    settings::set_asr_path(&app, &cached)?;
    if let Err(err) = engine::restart(&app, &engine) {
        log::warn!("No pude reiniciar el motor con ASR: {err}");
    }
    settings::app_state(&app)
}

#[tauri::command]
async fn download_asr(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    state: State<'_, DownloadInner>,
) -> Result<AppState, String> {
    let path = models::download_asr(&app, &state.progress).await?;
    settings::set_asr_path(&app, &path)?;
    if let Err(err) = engine::restart(&app, &engine) {
        log::warn!("No pude reiniciar el motor con ASR: {err}");
    }
    settings::app_state(&app)
}

#[tauri::command]
fn delete_asr(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<AppState, String> {
    engine::stop(&engine);
    let state = settings::delete_asr(&app)?;
    if let Err(err) = engine::start(&app, &engine) {
        log::warn!("No pude reiniciar el motor sin ASR: {err}");
    }
    Ok(state)
}

#[tauri::command]
fn get_app_state(app: tauri::AppHandle) -> Result<AppState, String> {
    settings::app_state(&app)
}

#[tauri::command]
fn accept_terms(app: tauri::AppHandle, version: String) -> Result<AppState, String> {
    settings::accept_terms(&app, &version)
}

#[tauri::command]
fn use_cached_model(app: tauri::AppHandle) -> Result<AppState, String> {
    let cached = models::find_cached_model()
        .ok_or_else(|| "No encontré el modelo en el caché de HuggingFace.".to_string())?;
    settings::set_model_path(&app, &cached)?;
    settings::app_state(&app)
}

#[tauri::command]
async fn download_model(
    app: tauri::AppHandle,
    state: State<'_, DownloadInner>,
) -> Result<AppState, String> {
    let path = models::download_model(&app, &state.progress).await?;
    settings::set_model_path(&app, &path)?;
    settings::app_state(&app)
}

#[tauri::command]
fn get_download_progress(state: State<'_, DownloadInner>) -> DownloadProgress {
    state
        .progress
        .lock()
        .expect("download progress lock")
        .clone()
}

#[tauri::command]
fn complete_onboarding(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<AppState, String> {
    let state = settings::complete_onboarding(&app)?;
    if let Err(err) = engine::start(&app, &engine) {
        log::warn!("No pude arrancar el motor: {err}");
    }
    Ok(state)
}

#[tauri::command]
fn reset_onboarding(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<AppState, String> {
    engine::stop(&engine);
    settings::reset_onboarding(&app)
}

#[tauri::command]
fn delete_model(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<AppState, String> {
    engine::stop(&engine);
    settings::delete_model(&app)
}

#[tauri::command]
fn open_models_dir(app: tauri::AppHandle) -> Result<(), String> {
    let dir = settings::models_dir(&app)?;
    std::process::Command::new("open")
        .arg(dir)
        .spawn()
        .map_err(|err| format!("No pude abrir la carpeta: {err}"))?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(DownloadInner::default())
        .manage(engine::EngineInner::default())
        .invoke_handler(tauri::generate_handler![
            engine_status,
            start_engine,
            restart_engine,
            engine_logs,
            synthesize,
            list_history,
            history_audio,
            delete_history,
            reveal_history,
            open_history_dir,
            merge_segments,
            export_wav,
            list_voices,
            create_voice,
            create_designed_voice,
            delete_voice,
            voice_audio,
            use_cached_asr,
            download_asr,
            delete_asr,
            get_app_state,
            accept_terms,
            use_cached_model,
            download_model,
            get_download_progress,
            complete_onboarding,
            reset_onboarding,
            delete_model,
            open_models_dir
        ])
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let handle = app.handle().clone();
            if settings::load(&handle).onboarding_completed {
                let engine = app.state::<engine::EngineInner>();
                if let Err(err) = engine::start(&handle, &engine) {
                    log::warn!("No pude arrancar el motor al inicio: {err}");
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            if let Some(engine) = app_handle.try_state::<engine::EngineInner>() {
                engine::stop(&engine);
            }
        }
    });
}
