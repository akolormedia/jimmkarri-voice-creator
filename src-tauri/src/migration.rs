use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::AppHandle;
use tauri::Manager;

const OLD_APP_DIR: &str = "com.jimmkarri.voicecreator";
const OLD_PROJECTS_DIR: &str = "Jimmkarri Projects";
const NEW_PROJECTS_DIR: &str = "Lukuma Projects";

pub fn migrate_legacy(app: &AppHandle) -> Result<(), String> {
    let home = dirs::home_dir().ok_or_else(|| "No encontré el home del usuario.".to_string())?;
    let old_app = home
        .join("Library")
        .join("Application Support")
        .join(OLD_APP_DIR);
    let new_app = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("No pude resolver Application Support: {err}"))?;

    if old_app.exists() {
        if let Some(parent) = new_app.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("No pude crear {}: {err}", parent.display()))?;
        }
        if !new_app.exists() {
            fs::rename(&old_app, &new_app).map_err(|err| {
                format!(
                    "No pude mover {} a {}: {err}",
                    old_app.display(),
                    new_app.display()
                )
            })?;
        } else {
            merge_missing(&old_app, &new_app)
                .map_err(|err| format!("No pude fusionar datos antiguos: {err}"))?;
        }
        rewrite_app_paths(&new_app, &old_app, &new_app)?;
        log::info!("Datos migrados de {OLD_APP_DIR} a {}", new_app.display());
    }

    let old_projects = home.join("Documents").join(OLD_PROJECTS_DIR);
    let new_projects = home.join("Documents").join(NEW_PROJECTS_DIR);
    if old_projects.exists() {
        if !new_projects.exists() {
            fs::rename(&old_projects, &new_projects).map_err(|err| {
                format!(
                    "No pude mover {} a {}: {err}",
                    old_projects.display(),
                    new_projects.display()
                )
            })?;
        } else {
            merge_missing(&old_projects, &new_projects)
                .map_err(|err| format!("No pude fusionar proyectos antiguos: {err}"))?;
        }
        rewrite_projects(&new_projects)?;
        log::info!("Proyectos migrados a {}", new_projects.display());
    }

    Ok(())
}

fn merge_missing(src: &Path, dst: &Path) -> io::Result<()> {
    if !dst.exists() {
        return fs::rename(src, dst);
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let source = entry.path();
        let target = dst.join(entry.file_name());
        if !target.exists() {
            fs::rename(&source, &target)?;
        } else if source.is_dir() && target.is_dir() {
            merge_missing(&source, &target)?;
        }
    }
    Ok(())
}

fn rewrite_app_paths(new_app: &Path, old_app: &Path, new_root: &Path) -> Result<(), String> {
    let old_prefix = old_app.display().to_string();
    let new_prefix = new_root.display().to_string();
    for relative in [
        "settings.json",
        "voices/voices.json",
        "history/history.json",
    ] {
        let path = new_app.join(relative);
        if path.is_file() {
            rewrite_json_paths(&path, &old_prefix, &new_prefix)?;
        }
    }

    // PLF-A projects keep relative asset paths; only the app tag needs updating.
    let projects_root = dirs::document_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(NEW_PROJECTS_DIR);
    if projects_root.exists() {
        rewrite_plfa_tree(&projects_root)?;
    }
    Ok(())
}

fn rewrite_json_paths(path: &Path, old_prefix: &str, new_prefix: &str) -> Result<(), String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("No pude leer {}: {err}", path.display()))?;
    let mut value: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|err| format!("JSON inválido en {}: {err}", path.display()))?;
    replace_json_strings(&mut value, old_prefix, new_prefix);
    let pretty = serde_json::to_string_pretty(&value)
        .map_err(|err| format!("No pude serializar {}: {err}", path.display()))?;
    fs::write(path, pretty).map_err(|err| format!("No pude guardar {}: {err}", path.display()))?;
    Ok(())
}

fn replace_json_strings(value: &mut serde_json::Value, old_prefix: &str, new_prefix: &str) {
    match value {
        serde_json::Value::String(text) => {
            if text.contains(old_prefix) {
                *text = text.replace(old_prefix, new_prefix);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                replace_json_strings(item, old_prefix, new_prefix);
            }
        }
        serde_json::Value::Object(map) => {
            for item in map.values_mut() {
                replace_json_strings(item, old_prefix, new_prefix);
            }
        }
        _ => {}
    }
}

fn rewrite_projects(root: &Path) -> Result<(), String> {
    rewrite_plfa_tree(root)
}

fn rewrite_plfa_tree(root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|err| format!("No pude leer proyectos: {err}"))? {
        let entry = entry.map_err(|err| format!("No pude leer proyectos: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            rewrite_plfa_tree(&path)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("plfa") {
            let text = fs::read_to_string(&path)
                .map_err(|err| format!("No pude leer {}: {err}", path.display()))?;
            let updated = text
                .replace("app:jimmkarri", "app:lukuma")
                .replace("com.jimmkarri.voicecreator", "com.lukuma.voicecreator")
                .replace("Jimmkarri Projects", "Lukuma Projects")
                .replace("Jimmkarri Voice Creator", "Lukuma Voice Creator")
                .replace("Jimmkarri", "Lukuma");
            if updated != text {
                fs::write(&path, updated)
                    .map_err(|err| format!("No pude actualizar {}: {err}", path.display()))?;
            }
        }
    }
    Ok(())
}
