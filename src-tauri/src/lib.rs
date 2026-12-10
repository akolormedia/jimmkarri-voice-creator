use jimmkarri_core::{EngineState, EngineStatus};

#[tauri::command]
fn engine_status() -> EngineStatus {
    EngineStatus {
        state: EngineState::Ready,
        backend: "MLX".to_string(),
        device: "Apple Silicon".to_string(),
        message: "Motor listo (mock del Slice 1)".to_string(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![engine_status])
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
