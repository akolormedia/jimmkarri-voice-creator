use jimmkarri_core::EngineStatus;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(inline_js = r#"
export function invoke_command(cmd) {
  if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) {
    return window.__TAURI_INTERNALS__.invoke(cmd);
  }
  return Promise.resolve(null);
}
"#)]
extern "C" {
    fn invoke_command(cmd: &str) -> js_sys::Promise;
}

/// Devuelve `None` cuando la UI corre en el navegador (sin Tauri).
pub async fn engine_status() -> Option<EngineStatus> {
    let promise = invoke_command("engine_status");
    let value = JsFuture::from(promise).await.ok()?;
    if value.is_null() || value.is_undefined() {
        return None;
    }
    serde_wasm_bindgen::from_value(value).ok()
}
