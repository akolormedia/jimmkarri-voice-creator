use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use chrono::Utc;
use jimmkarri_core::{HistoryEntry, SynthMeta, SynthRequest, SynthResult};
use tauri::AppHandle;

use crate::settings;

const INDEX_FILE: &str = "history.json";

fn history_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = settings::app_data_dir(app)?.join("history");
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    Ok(dir)
}

fn index_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(history_dir(app)?.join(INDEX_FILE))
}

fn write_index(app: &AppHandle, entries: &[HistoryEntry]) -> Result<(), String> {
    let path = index_path(app)?;
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(entries)
        .map_err(|err| format!("No pude serializar el historial: {err}"))?;
    fs::write(&tmp, raw).map_err(|err| format!("No pude escribir el historial: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("No pude guardar el historial: {err}"))?;
    Ok(())
}

fn title_from(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut title: String = line.chars().take(90).collect();
    if line.chars().count() > 90 {
        title.push('…');
    }
    if title.is_empty() {
        "Audio sin título".to_string()
    } else {
        title
    }
}

pub fn list(app: &AppHandle) -> Result<Vec<HistoryEntry>, String> {
    let path = index_path(app)?;
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(_) => return Ok(Vec::new()),
    };
    let mut entries: Vec<HistoryEntry> = serde_json::from_str(&raw).unwrap_or_default();
    entries.retain(|entry| PathBuf::from(&entry.path).is_file());
    entries.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(entries)
}

pub fn save(
    app: &AppHandle,
    request: &SynthRequest,
    meta: Option<&SynthMeta>,
    result: &SynthResult,
) -> Result<HistoryEntry, String> {
    if result.audio_b64.trim().is_empty() {
        return Err("El motor devolvió un audio vacío.".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(result.audio_b64.as_bytes())
        .map_err(|err| format!("Audio inválido para el historial: {err}"))?;

    let dir = history_dir(app)?;
    let id = format!("h{}", Utc::now().timestamp_millis());
    let path = dir.join(format!("{id}.wav"));
    fs::write(&path, &bytes).map_err(|err| format!("No pude guardar el audio: {err}"))?;

    let mode = meta
        .and_then(|meta| meta.mode.clone())
        .filter(|mode| !mode.trim().is_empty())
        .unwrap_or_else(|| "create".to_string());
    let voice_name = meta
        .and_then(|meta| meta.voice_name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            if mode == "design" {
                "Voz diseñada".to_string()
            } else {
                "Voz automática".to_string()
            }
        });

    let entry = HistoryEntry {
        id,
        created: Utc::now().to_rfc3339(),
        created_label: chrono::Local::now().format("%d/%m %H:%M").to_string(),
        title: title_from(&request.text),
        text: request.text.clone(),
        voice_name,
        voice_id: meta.and_then(|meta| meta.voice_id.clone()),
        language: request.language.clone(),
        duration: result.duration,
        num_steps: result.num_steps,
        guidance_scale: request.guidance_scale,
        mode,
        path: path.display().to_string(),
        batch_id: meta.and_then(|meta| meta.batch_id.clone()),
    };

    let mut entries = list(app)?;
    entries.insert(0, entry.clone());
    if let Err(err) = write_index(app, &entries) {
        let _ = fs::remove_file(&path);
        return Err(err);
    }
    Ok(entry)
}

pub fn audio(app: &AppHandle, id: &str) -> Result<String, String> {
    let entries = list(app)?;
    let entry = entries
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| "No encontré ese audio.".to_string())?;
    let bytes = fs::read(&entry.path).map_err(|err| format!("No pude leer el audio: {err}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

pub fn delete(app: &AppHandle, id: &str) -> Result<Vec<HistoryEntry>, String> {
    let mut entries = list(app)?;
    let removed = entries
        .iter()
        .position(|entry| entry.id == id)
        .map(|index| entries.remove(index))
        .ok_or_else(|| "No encontré ese audio.".to_string())?;

    let root = history_dir(app)?;
    let path = PathBuf::from(&removed.path);
    if path.starts_with(&root) {
        let _ = fs::remove_file(&path);
    }
    write_index(app, &entries)?;
    Ok(entries)
}

pub fn reveal(app: &AppHandle, id: &str) -> Result<(), String> {
    let entries = list(app)?;
    let entry = entries
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| "No encontré ese audio.".to_string())?;
    std::process::Command::new("open")
        .arg("-R")
        .arg(&entry.path)
        .spawn()
        .map_err(|err| format!("No pude abrir el Finder: {err}"))?;
    Ok(())
}

pub fn open_dir(app: &AppHandle) -> Result<(), String> {
    let dir = history_dir(app)?;
    std::process::Command::new("open")
        .arg(dir)
        .spawn()
        .map_err(|err| format!("No pude abrir la carpeta: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_use_the_first_non_empty_line() {
        assert_eq!(title_from("  \nHola mundo\nSegunda línea"), "Hola mundo");
        assert_eq!(title_from("   "), "Audio sin título");
    }

    #[test]
    fn titles_are_truncated() {
        let long = "a".repeat(120);
        let title = title_from(&long);
        assert_eq!(title.chars().count(), 91);
        assert!(title.ends_with('…'));
    }
}
