mod audio;
mod engine;
mod eta;
mod history;
mod migration;
mod models;
mod monitor;
mod projects;
mod settings;
mod voices;

use std::sync::Mutex;

use base64::Engine as _;
use lukuma_core::{
    AppState, Calibration, CreateDesignedVoiceRequest, CreateVoiceRequest, DownloadProgress,
    EngineStatus, HistoryEntry, PlfaProject, Preferences, ProjectData, ProjectSummary, SynthMeta,
    SynthRequest, SynthResult, SystemMetrics, VoiceProfile,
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
fn get_calibration(app: tauri::AppHandle) -> Calibration {
    eta::load(&app)
}

#[tauri::command]
fn system_metrics(state: State<'_, monitor::MonitorState>) -> SystemMetrics {
    monitor::sample(&state)
}

#[tauri::command]
fn engine_pack_version(app: tauri::AppHandle) -> Option<String> {
    engine::pack_version(&app)
}

#[tauri::command]
fn get_preferences(app: tauri::AppHandle) -> Preferences {
    settings::preferences(&app)
}

#[tauri::command]
fn update_preferences(
    app: tauri::AppHandle,
    export_dir: Option<String>,
    theme: Option<String>,
) -> Result<Preferences, String> {
    settings::update_preferences(&app, export_dir, theme)
}

#[tauri::command]
fn pick_folder(prompt: String) -> Result<Option<String>, String> {
    let escaped = prompt.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("POSIX path of (choose folder with prompt \"{escaped}\")");
    let output = std::process::Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|err| format!("No pude abrir el selector de carpetas: {err}"))?;
    if output.status.success() {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Ok((!path.is_empty()).then_some(path));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("User canceled") || stderr.contains("-128") {
        Ok(None)
    } else {
        Err(format!("No pude elegir la carpeta: {stderr}"))
    }
}

#[tauri::command]
fn open_logs_dir(app: tauri::AppHandle) -> Result<(), String> {
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|err| format!("No pude resolver la carpeta de logs: {err}"))?;
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    std::process::Command::new("open")
        .arg(&dir)
        .spawn()
        .map_err(|err| format!("No pude abrir los logs: {err}"))?;
    Ok(())
}

#[tauri::command]
async fn import_engine_pack(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    source: String,
) -> Result<EngineStatus, String> {
    engine::stop(&engine);
    let app_for_copy = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        engine::import_pack(&app_for_copy, std::path::Path::new(&source))
    })
    .await
    .map_err(|err| format!("La actualización se interrumpió: {err}"))?;
    match result {
        Ok(_) => engine::start(&app, &engine),
        Err(err) => {
            if let Err(restart_err) = engine::start(&app, &engine) {
                log::warn!(
                    "No pude reiniciar el motor tras fallar la actualización: {restart_err}"
                );
            }
            Err(err)
        }
    }
}

#[tauri::command]
async fn import_model_pack(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    kind: String,
    source: String,
) -> Result<AppState, String> {
    let app_for_copy = app.clone();
    let kind_for_copy = kind.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        models::import_pack(&app_for_copy, &kind_for_copy, std::path::Path::new(&source))
    })
    .await
    .map_err(|err| format!("La importación se interrumpió: {err}"))??;
    if kind == "asr" {
        settings::set_asr_path(&app, &path)?;
    } else {
        settings::set_model_path(&app, &path)?;
    }
    if let Err(err) = engine::restart(&app, &engine) {
        log::warn!("No pude reiniciar el motor tras importar el pack: {err}");
    }
    settings::app_state(&app)
}

#[tauri::command]
async fn calibrate_eta(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
) -> Result<Calibration, String> {
    eta::calibrate(&app, &engine).await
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
fn export_wav(app: tauri::AppHandle, audio_b64: String, title: String) -> Result<String, String> {
    let dir = settings::export_target(&app)?;
    audio::export_wav(&audio_b64, &title, &dir).map(|path| path.display().to_string())
}

#[tauri::command]
fn list_projects() -> Result<Vec<ProjectSummary>, String> {
    projects::list()
}

#[tauri::command]
fn create_project(name: String, context: String) -> Result<ProjectData, String> {
    projects::create(&name, &context)
}

#[tauri::command]
fn open_project(path: String) -> Result<ProjectData, String> {
    projects::open(std::path::Path::new(&path))
}

#[tauri::command]
fn save_project(path: String, project: PlfaProject) -> Result<ProjectData, String> {
    projects::save(std::path::Path::new(&path), project)
}

#[tauri::command]
fn delete_project(path: String) -> Result<(), String> {
    projects::delete(std::path::Path::new(&path))
}

#[tauri::command]
fn reveal_project(path: String) -> Result<(), String> {
    projects::reveal(std::path::Path::new(&path))
}

#[tauri::command]
fn add_project_lane(path: String, name: String) -> Result<ProjectData, String> {
    projects::add_lane(std::path::Path::new(&path), &name)
}

#[tauri::command]
fn update_project_lane(
    path: String,
    lane_id: String,
    name: Option<String>,
    gain: Option<f32>,
    mute: Option<bool>,
) -> Result<ProjectData, String> {
    projects::update_lane(std::path::Path::new(&path), &lane_id, name, gain, mute)
}

#[tauri::command]
fn delete_project_lane(path: String, lane_id: String) -> Result<ProjectData, String> {
    projects::delete_lane(std::path::Path::new(&path), &lane_id)
}

#[tauri::command]
async fn import_project_audio(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    path: String,
    filename: String,
    audio_b64: String,
) -> Result<ProjectData, String> {
    projects::import_audio(
        &app,
        &engine,
        std::path::Path::new(&path),
        &filename,
        &audio_b64,
    )
    .await
}

#[tauri::command]
fn add_history_to_project(
    app: tauri::AppHandle,
    path: String,
    history_id: String,
) -> Result<ProjectData, String> {
    projects::add_history_asset(&app, std::path::Path::new(&path), &history_id)
}

#[tauri::command]
fn add_media_to_lane(
    path: String,
    clip_id: String,
    lane_id: String,
) -> Result<ProjectData, String> {
    projects::add_media_to_lane(std::path::Path::new(&path), &clip_id, &lane_id)
}

#[tauri::command]
fn remove_project_media(path: String, clip_id: String) -> Result<ProjectData, String> {
    projects::remove_media(std::path::Path::new(&path), &clip_id)
}

#[tauri::command]
fn project_audio(path: String, clip_id: String) -> Result<String, String> {
    projects::project_audio(std::path::Path::new(&path), &clip_id)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_project_entry(
    path: String,
    entry_index: usize,
    in_point: Option<f64>,
    out_point: Option<f64>,
    lane_id: Option<String>,
    gain: Option<f32>,
    fade_in: Option<f32>,
    fade_out: Option<f32>,
) -> Result<ProjectData, String> {
    projects::update_entry(
        std::path::Path::new(&path),
        entry_index,
        in_point,
        out_point,
        lane_id,
        gain,
        fade_in,
        fade_out,
    )
}

#[tauri::command]
fn split_project_entry(path: String, entry_index: usize, at: f64) -> Result<ProjectData, String> {
    projects::split_entry(std::path::Path::new(&path), entry_index, at)
}

#[tauri::command]
fn remove_project_entry(path: String, entry_index: usize) -> Result<ProjectData, String> {
    projects::remove_entry(std::path::Path::new(&path), entry_index)
}

#[tauri::command]
fn preview_project(path: String) -> Result<String, String> {
    projects::preview(std::path::Path::new(&path))
}

#[tauri::command]
async fn generate_project_audio(
    app: tauri::AppHandle,
    engine: State<'_, engine::EngineInner>,
    path: String,
    request: SynthRequest,
    meta: SynthMeta,
) -> Result<ProjectData, String> {
    projects::generate_audio(&app, &engine, std::path::Path::new(&path), request, meta).await
}

#[tauri::command]
fn export_project_mix(app: tauri::AppHandle, path: String) -> Result<String, String> {
    projects::export_mix(&app, std::path::Path::new(&path))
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
        .manage(monitor::MonitorState::new())
        .invoke_handler(tauri::generate_handler![
            engine_status,
            start_engine,
            restart_engine,
            engine_logs,
            synthesize,
            get_calibration,
            calibrate_eta,
            system_metrics,
            engine_pack_version,
            get_preferences,
            update_preferences,
            pick_folder,
            open_logs_dir,
            import_engine_pack,
            import_model_pack,
            list_history,
            history_audio,
            delete_history,
            reveal_history,
            open_history_dir,
            merge_segments,
            export_wav,
            list_projects,
            create_project,
            open_project,
            save_project,
            delete_project,
            reveal_project,
            add_project_lane,
            update_project_lane,
            delete_project_lane,
            import_project_audio,
            add_history_to_project,
            add_media_to_lane,
            remove_project_media,
            project_audio,
            update_project_entry,
            split_project_entry,
            remove_project_entry,
            preview_project,
            generate_project_audio,
            export_project_mix,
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
            if let Err(err) = migration::migrate_legacy(&handle) {
                log::warn!("No pude migrar los datos antiguos: {err}");
            }
            if let Err(err) = engine::recover_pack(&handle) {
                log::warn!("No pude recuperar el engine pack: {err}");
            }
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
