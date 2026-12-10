use std::cell::RefCell;

use jimmkarri_core::{
    AppState, DownloadProgress, EngineStatus, ModelState, SynthRequest, SynthResult,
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
"#)]
extern "C" {
    fn invoke_cmd(cmd: &str, args: JsValue) -> js_sys::Promise;
}

thread_local! {
    static MOCK_STATE: RefCell<AppState> = RefCell::new(AppState::mock_onboarding());
    static MOCK_PROGRESS: RefCell<DownloadProgress> = RefCell::new(DownloadProgress::default());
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

pub async fn synthesize(request: SynthRequest) -> Result<SynthResult, String> {
    let args = to_args(json!({ "request": request }))?;
    match invoke_typed::<SynthResult>("synthesize", args).await? {
        Some(result) => Ok(result),
        None => Err("La síntesis real solo está disponible en la app de escritorio.".to_string()),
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
