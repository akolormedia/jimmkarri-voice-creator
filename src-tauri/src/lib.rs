mod models;
mod settings;

use std::sync::Mutex;

use jimmkarri_core::{AppState, DownloadProgress, EngineState, EngineStatus};
use tauri::State;

#[derive(Default)]
struct DownloadInner {
    progress: Mutex<DownloadProgress>,
}

#[tauri::command]
fn engine_status() -> EngineStatus {
    EngineStatus {
        state: EngineState::Ready,
        backend: "MLX".to_string(),
        device: "Apple Silicon".to_string(),
        message: "Motor listo (mock del Slice 1)".to_string(),
    }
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
fn complete_onboarding(app: tauri::AppHandle) -> Result<AppState, String> {
    settings::complete_onboarding(&app)
}

#[tauri::command]
fn reset_onboarding(app: tauri::AppHandle) -> Result<AppState, String> {
    settings::reset_onboarding(&app)
}

#[tauri::command]
fn delete_model(app: tauri::AppHandle) -> Result<AppState, String> {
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
    tauri::Builder::default()
        .manage(DownloadInner::default())
        .invoke_handler(tauri::generate_handler![
            engine_status,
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
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
