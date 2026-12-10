use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use chrono::Utc;
use jimmkarri_core::{CreateVoiceRequest, VoiceProfile};
use tauri::AppHandle;

use crate::engine;
use crate::settings;

const INDEX_FILE: &str = "voices.json";
const MAX_AUDIO_BASE64: usize = 48 * 1024 * 1024;

fn voices_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = settings::app_data_dir(app)?.join("voices");
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    Ok(dir)
}

fn index_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(voices_dir(app)?.join(INDEX_FILE))
}

fn write_index(app: &AppHandle, voices: &[VoiceProfile]) -> Result<(), String> {
    let path = index_path(app)?;
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(voices)
        .map_err(|err| format!("No pude serializar las voces: {err}"))?;
    fs::write(&tmp, raw).map_err(|err| format!("No pude escribir las voces: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("No pude guardar las voces: {err}"))?;
    Ok(())
}

pub fn list(app: &AppHandle) -> Result<Vec<VoiceProfile>, String> {
    let path = index_path(app)?;
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(_) => return Ok(Vec::new()),
    };
    let mut voices: Vec<VoiceProfile> = serde_json::from_str(&raw).unwrap_or_default();
    voices.retain(|voice| PathBuf::from(&voice.path).is_file());
    voices.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(voices)
}

pub async fn create(
    app: &AppHandle,
    engine_inner: &engine::EngineInner,
    request: CreateVoiceRequest,
) -> Result<VoiceProfile, String> {
    if !request.consent {
        return Err("Debes confirmar que tienes permiso para clonar esta voz.".to_string());
    }
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return Err("Ponle un nombre a la voz.".to_string());
    }
    if name.chars().count() > 60 {
        return Err("El nombre es demasiado largo (máximo 60 caracteres).".to_string());
    }
    if request.audio_b64.trim().is_empty() {
        return Err("Graba o importa un audio de referencia.".to_string());
    }
    if request.audio_b64.len() > MAX_AUDIO_BASE64 {
        return Err("El audio es demasiado grande (máximo ~35 MB).".to_string());
    }

    let (wav, duration, transcript) = engine::prepare_voice(app, engine_inner, &request).await?;
    if duration < 2.0 {
        return Err("La muestra es demasiado corta (mínimo 2 segundos).".to_string());
    }
    if transcript.trim().is_empty() {
        return Err(
            "No pude transcribir la muestra. Escribe la transcripción de referencia.".to_string(),
        );
    }

    let id = format!("v{}", Utc::now().timestamp_millis());
    let dir = voices_dir(app)?.join(&id);
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    let path = dir.join("ref.wav");
    fs::write(&path, &wav).map_err(|err| format!("No pude guardar la voz: {err}"))?;

    let profile = VoiceProfile {
        id,
        name,
        language: if request.language.trim().is_empty() {
            "auto".to_string()
        } else {
            request.language.trim().to_string()
        },
        ref_text: transcript,
        path: path.display().to_string(),
        duration,
        consent: true,
        created: Utc::now().to_rfc3339(),
    };

    let mut voices = list(app)?;
    voices.insert(0, profile.clone());
    write_index(app, &voices)?;
    Ok(profile)
}

pub fn audio(app: &AppHandle, id: &str) -> Result<String, String> {
    let voices = list(app)?;
    let voice = voices
        .into_iter()
        .find(|voice| voice.id == id)
        .ok_or_else(|| "No encontré esa voz.".to_string())?;
    let bytes = fs::read(&voice.path).map_err(|err| format!("No pude leer la voz: {err}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

pub fn delete(app: &AppHandle, id: &str) -> Result<Vec<VoiceProfile>, String> {
    let mut voices = list(app)?;
    let removed = voices
        .iter()
        .position(|voice| voice.id == id)
        .map(|index| voices.remove(index))
        .ok_or_else(|| "No encontré esa voz.".to_string())?;

    let root = voices_dir(app)?;
    let dir = PathBuf::from(&removed.path);
    if let Some(parent) = dir.parent() {
        if parent.starts_with(&root)
            && parent.file_name().and_then(|name| name.to_str()) == Some(id)
        {
            let _ = fs::remove_dir_all(parent);
        }
    }
    write_index(app, &voices)?;
    Ok(voices)
}
