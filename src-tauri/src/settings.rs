use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use lukuma_core::{AppState, Preferences, TERMS_VERSION};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::models;

fn default_theme() -> String {
    "dark".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub terms_version: String,
    pub terms_accepted_at: Option<String>,
    pub onboarding_completed: bool,
    pub model_path: Option<String>,
    #[serde(default)]
    pub asr_path: Option<String>,
    #[serde(default)]
    pub export_dir: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            terms_version: String::new(),
            terms_accepted_at: None,
            onboarding_completed: false,
            model_path: None,
            asr_path: None,
            export_dir: None,
            theme: default_theme(),
        }
    }
}

pub fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|err| format!("No pude resolver Application Support: {err}"))
}

pub fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app_data_dir(app)?.join("models");
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    Ok(dir)
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    let Ok(path) = settings_path(app) else {
        return Settings::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = settings_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("No pude crear {}: {err}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|err| format!("No pude serializar ajustes: {err}"))?;
    fs::write(&tmp, raw).map_err(|err| format!("No pude escribir ajustes: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("No pude guardar ajustes: {err}"))?;
    Ok(())
}

pub fn preferences(app: &AppHandle) -> Preferences {
    let settings = load(app);
    Preferences {
        export_dir: settings.export_dir,
        theme: settings.theme,
    }
}

pub fn update_preferences(
    app: &AppHandle,
    export_dir: Option<String>,
    theme: Option<String>,
) -> Result<Preferences, String> {
    let mut settings = load(app);
    if let Some(dir) = export_dir {
        let dir = dir.trim();
        if dir.is_empty() {
            settings.export_dir = None;
        } else {
            let path = PathBuf::from(dir);
            fs::create_dir_all(&path)
                .map_err(|err| format!("No pude crear la carpeta de exportación: {err}"))?;
            if !path.is_dir() {
                return Err("La ruta de exportación no es una carpeta.".to_string());
            }
            settings.export_dir = Some(path.display().to_string());
        }
    }
    if let Some(theme) = theme {
        let theme = theme.trim().to_ascii_lowercase();
        if theme != "dark" && theme != "light" {
            return Err("Tema no válido.".to_string());
        }
        settings.theme = theme;
    }
    save(app, &settings)?;
    Ok(preferences(app))
}

pub fn export_dir(app: &AppHandle) -> Option<PathBuf> {
    load(app)
        .export_dir
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
}

pub fn export_target(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(dir) = export_dir(app) {
        return Ok(dir);
    }
    dirs::download_dir().ok_or_else(|| "No encontré la carpeta de Descargas.".to_string())
}

pub fn terms_accepted(settings: &Settings) -> bool {
    settings.terms_version == TERMS_VERSION && settings.terms_accepted_at.is_some()
}

pub fn app_state(app: &AppHandle) -> Result<AppState, String> {
    let settings = load(app);
    let accepted = terms_accepted(&settings);
    let models_dir = models_dir(app)?;
    let model = models::status(settings.model_path.as_deref(), &models_dir);
    let asr = models::asr_status(settings.asr_path.as_deref(), &models_dir);
    Ok(AppState {
        terms_version: settings.terms_version.clone(),
        terms_accepted: accepted,
        terms_accepted_at: settings.terms_accepted_at.clone(),
        onboarding_completed: settings.onboarding_completed,
        models_dir: models_dir.display().to_string(),
        hf_cache_dir: models::hf_cache_dir().display().to_string(),
        models: vec![model, asr],
    })
}

pub fn accept_terms(app: &AppHandle, version: &str) -> Result<AppState, String> {
    if version != TERMS_VERSION {
        return Err("La versión de los términos no coincide. Actualiza la app.".to_string());
    }
    let mut settings = load(app);
    settings.terms_version = version.to_string();
    settings.terms_accepted_at = Some(Utc::now().to_rfc3339());
    save(app, &settings)?;
    app_state(app)
}

pub fn set_model_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let mut settings = load(app);
    settings.model_path = Some(path.display().to_string());
    save(app, &settings)
}

pub fn set_asr_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let mut settings = load(app);
    settings.asr_path = Some(path.display().to_string());
    save(app, &settings)
}

pub fn complete_onboarding(app: &AppHandle) -> Result<AppState, String> {
    let mut settings = load(app);
    if !terms_accepted(&settings) {
        return Err("Debes aceptar los términos antes de continuar.".to_string());
    }
    if settings.model_path.is_none() {
        if let Some(cache) = models::find_cached_model() {
            settings.model_path = Some(cache.display().to_string());
        }
    }
    let Some(path) = settings.model_path.as_deref() else {
        return Err("Instala o selecciona el modelo antes de continuar.".to_string());
    };
    if !models::verify_model_dir(Path::new(path)) {
        return Err("El modelo seleccionado está incompleto. Vuelve a instalarlo.".to_string());
    }
    settings.onboarding_completed = true;
    save(app, &settings)?;
    app_state(app)
}

pub fn reset_onboarding(app: &AppHandle) -> Result<AppState, String> {
    let mut settings = load(app);
    settings.onboarding_completed = false;
    settings.terms_version.clear();
    settings.terms_accepted_at = None;
    save(app, &settings)?;
    app_state(app)
}

pub fn delete_model(app: &AppHandle) -> Result<AppState, String> {
    let mut settings = load(app);
    if let Some(path) = settings.model_path.take() {
        let path = PathBuf::from(path);
        let managed = models_dir(app)?;
        if path.starts_with(&managed) && path.exists() {
            fs::remove_dir_all(&path)
                .map_err(|err| format!("No pude borrar {}: {err}", path.display()))?;
        }
    }
    save(app, &settings)?;
    app_state(app)
}

pub fn delete_asr(app: &AppHandle) -> Result<AppState, String> {
    let mut settings = load(app);
    if let Some(path) = settings.asr_path.take() {
        let path = PathBuf::from(path);
        if let Ok(managed) = models::asr_destination(app) {
            if path.starts_with(&managed) && path.exists() {
                fs::remove_dir_all(&path)
                    .map_err(|err| format!("No pude borrar {}: {err}", path.display()))?;
            }
        }
    }
    save(app, &settings)?;
    app_state(app)
}
