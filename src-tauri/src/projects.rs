use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use chrono::{DateTime, Local};
use lukuma_core::{ProjectData, ProjectSummary, SynthMeta, SynthRequest};
use lukuma_plfa::{
    Clip, Entry, Lane, PlfaProject, RawRef, TrackType, Voice as PlfaVoice,
    VoiceKind as PlfaVoiceKind,
};
use tauri::AppHandle;

use crate::audio;
use crate::engine;
use crate::history;
use crate::settings;
use crate::voices;

const ROOT_NAME: &str = "Lukuma Projects";
const DEFAULT_CONTEXT: &str = "Audio project created with Lukuma Voice Creator.";

pub fn root() -> Result<PathBuf, String> {
    let dir = dirs::document_dir()
        .ok_or_else(|| "No encontré la carpeta de Documentos.".to_string())?
        .join(ROOT_NAME);
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    Ok(dir)
}

fn ensure_project_path(path: &Path) -> Result<PathBuf, String> {
    let root = root()?
        .canonicalize()
        .map_err(|err| format!("No pude resolver Documentos: {err}"))?;
    let canonical = if path.exists() {
        path.canonicalize()
            .map_err(|err| format!("No encontré {}: {err}", path.display()))?
    } else {
        let parent = path
            .parent()
            .ok_or_else(|| "El proyecto no tiene carpeta.".to_string())?
            .canonicalize()
            .map_err(|err| format!("No encontré la carpeta del proyecto: {err}"))?;
        let name = path
            .file_name()
            .ok_or_else(|| "El proyecto no tiene nombre de archivo.".to_string())?;
        parent.join(name)
    };
    if !canonical.starts_with(&root)
        || canonical.extension().and_then(|ext| ext.to_str()) != Some("plfa")
    {
        return Err("El proyecto está fuera de Lukuma Projects.".to_string());
    }
    Ok(canonical)
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.chars().take(60) {
        if ch.is_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "proyecto".to_string()
    } else {
        slug
    }
}

fn title(project: &PlfaProject) -> Option<&str> {
    project
        .header_extra
        .iter()
        .find(|(key, _)| key == "title")
        .map(|(_, value)| value.as_str())
}

fn project_name(project: &PlfaProject) -> String {
    title(project)
        .map(str::to_string)
        .unwrap_or_else(|| project.project.clone())
}

fn set_title(project: &mut PlfaProject, name: &str) {
    project.header_extra.retain(|(key, _)| key != "title");
    project
        .header_extra
        .push(("title".to_string(), name.to_string()));
}

fn project_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("plfa"))
}

fn data_for(path: PathBuf, project: PlfaProject) -> ProjectData {
    let dir = path
        .parent()
        .map(|parent| parent.display().to_string())
        .unwrap_or_default();
    let validation = project.validate();
    ProjectData {
        path: path.display().to_string(),
        dir,
        name: project_name(&project),
        project,
        validation,
    }
}

fn load(path: &Path) -> Result<(PathBuf, PlfaProject), String> {
    let path = ensure_project_path(path)?;
    let raw = fs::read_to_string(&path)
        .map_err(|err| format!("No pude leer {}: {err}", path.display()))?;
    let project =
        PlfaProject::parse(&raw).map_err(|err| format!("PLF-A inválido: {}", err.message))?;
    Ok((path, project))
}

fn write_project(path: &Path, mut project: PlfaProject) -> Result<ProjectData, String> {
    let path = ensure_project_path(path)?;
    project.recalculate_duration();
    let text = project.to_plfa();
    let tmp = path.with_extension("plfa.tmp");
    fs::write(&tmp, text).map_err(|err| format!("No pude escribir el proyecto: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("No pude guardar el proyecto: {err}"))?;
    Ok(data_for(path, project))
}

pub fn list() -> Result<Vec<ProjectSummary>, String> {
    let root = root()?;
    let mut projects = Vec::new();
    for entry in fs::read_dir(root)
        .map_err(|err| format!("No pude leer proyectos: {err}"))?
        .flatten()
    {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(path) = project_file(&dir) else {
            continue;
        };
        let updated = path
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(|time| {
                DateTime::<Local>::from(time)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        match fs::read_to_string(&path)
            .map_err(|err| err.to_string())
            .and_then(|raw| PlfaProject::parse(&raw).map_err(|err| err.message))
        {
            Ok(project) => projects.push(ProjectSummary {
                path: path.display().to_string(),
                name: project_name(&project),
                duration: project.duration as f32,
                sample_rate: project.sample_rate,
                lanes: project.lanes.len(),
                clips: project.clips.len(),
                updated,
                error: None,
            }),
            Err(error) => projects.push(ProjectSummary {
                path: path.display().to_string(),
                name: dir
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Proyecto")
                    .to_string(),
                duration: 0.0,
                sample_rate: 0,
                lanes: 0,
                clips: 0,
                updated,
                error: Some(error),
            }),
        }
    }
    projects.sort_by(|a, b| b.updated.cmp(&a.updated));
    Ok(projects)
}

pub fn create(name: &str, context: &str) -> Result<ProjectData, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Ponle un nombre al proyecto.".to_string());
    }
    let root = root()?;
    let slug = slugify(name);
    let mut dir = root.join(&slug);
    let mut suffix = 2;
    while dir.exists() {
        dir = root.join(format!("{slug}-{suffix}"));
        suffix += 1;
        if suffix > 999 {
            return Err("Hay demasiados proyectos con ese nombre.".to_string());
        }
    }
    fs::create_dir_all(dir.join("assets"))
        .map_err(|err| format!("No pude crear el proyecto: {err}"))?;
    let file_name = dir
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("proyecto")
        .to_string();
    let path = dir.join(format!("{file_name}.plfa"));
    let mut project = PlfaProject::new(
        file_name,
        if context.trim().is_empty() {
            DEFAULT_CONTEXT
        } else {
            context.trim()
        },
    );
    set_title(&mut project, name);
    match write_project(&path, project) {
        Ok(data) => Ok(data),
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            Err(err)
        }
    }
}

pub fn open(path: &Path) -> Result<ProjectData, String> {
    let (path, project) = load(path)?;
    Ok(data_for(path, project))
}

pub fn save(path: &Path, project: PlfaProject) -> Result<ProjectData, String> {
    write_project(path, project)
}

pub fn delete(path: &Path) -> Result<(), String> {
    let path = ensure_project_path(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?;
    fs::remove_dir_all(dir).map_err(|err| format!("No pude borrar el proyecto: {err}"))?;
    Ok(())
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let path = ensure_project_path(path)?;
    std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map_err(|err| format!("No pude abrir el Finder: {err}"))?;
    Ok(())
}

pub fn add_lane(path: &Path, name: &str) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    let id = project.next_lane_id();
    let fallback = format!("Canal {}", project.lanes.len() + 1);
    project.lanes.push(Lane {
        id,
        name: if name.trim().is_empty() {
            fallback
        } else {
            name.trim().to_string()
        },
        gain: 1.0,
        mute: false,
        extra: Vec::new(),
    });
    write_project(&path, project)
}

pub fn update_lane(
    path: &Path,
    lane_id: &str,
    name: Option<String>,
    gain: Option<f32>,
    mute: Option<bool>,
) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    let lane = project
        .lanes
        .iter_mut()
        .find(|lane| lane.id == lane_id)
        .ok_or_else(|| "No encontré ese canal.".to_string())?;
    if let Some(name) = name {
        if !name.trim().is_empty() {
            lane.name = name.trim().to_string();
        }
    }
    if let Some(gain) = gain {
        lane.gain = gain.clamp(0.0, 2.0);
    }
    if let Some(mute) = mute {
        lane.mute = mute;
    }
    write_project(&path, project)
}

pub fn delete_lane(path: &Path, lane_id: &str) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    if project.lanes.len() <= 1 {
        return Err("El proyecto necesita al menos un canal.".to_string());
    }
    if project
        .entries
        .iter()
        .any(|entry| entry.lane.as_deref() == Some(lane_id))
    {
        return Err("Mueve o borra los clips de ese canal antes de eliminarlo.".to_string());
    }
    project.lanes.retain(|lane| lane.id != lane_id);
    write_project(&path, project)
}

pub async fn import_audio(
    app: &AppHandle,
    engine_inner: &engine::EngineInner,
    path: &Path,
    filename: &str,
    audio_b64: &str,
) -> Result<ProjectData, String> {
    let (bytes, duration, sample_rate) =
        engine::normalize_audio(app, engine_inner, audio_b64, filename).await?;
    let (path, mut project) = load(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?
        .to_path_buf();
    fs::create_dir_all(dir.join("assets")).map_err(|err| format!("No pude crear assets: {err}"))?;
    let clip_id = project.next_clip_id();
    let relative = format!("assets/{clip_id}.wav");
    fs::write(dir.join(&relative), bytes)
        .map_err(|err| format!("No pude guardar el audio importado: {err}"))?;
    let display = Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Audio importado")
        .to_string();
    project.clips.push(Clip {
        id: clip_id,
        file: relative,
        duration: duration as f64,
        sample_rate,
        channels: 1,
        origin: Some("import".to_string()),
        voice: None,
        name: Some(display),
        text: None,
        language: None,
        mode: None,
        steps: None,
        guidance: None,
        extra: Vec::new(),
    });
    write_project(&path, project)
}

pub fn add_history_asset(
    app: &AppHandle,
    path: &Path,
    history_id: &str,
) -> Result<ProjectData, String> {
    let entry = history::list(app)?
        .into_iter()
        .find(|entry| entry.id == history_id)
        .ok_or_else(|| "No encontré ese audio en el historial.".to_string())?;
    let (path, mut project) = load(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?
        .to_path_buf();
    fs::create_dir_all(dir.join("assets")).map_err(|err| format!("No pude crear assets: {err}"))?;

    let voice_ref = if let Some(vid) = &entry.voice_id {
        if let Some(existing) = project
            .voices
            .iter()
            .find(|voice| voice.vid.as_deref() == Some(vid))
        {
            Some(existing.id.clone())
        } else {
            let kind = voices::list(app)
                .ok()
                .and_then(|list| list.into_iter().find(|voice| &voice.id == vid))
                .map(|voice| {
                    if voice.is_designed() {
                        PlfaVoiceKind::Designed
                    } else {
                        PlfaVoiceKind::Cloned
                    }
                })
                .unwrap_or(PlfaVoiceKind::Cloned);
            let id = project.next_voice_id();
            project.voices.push(PlfaVoice {
                id: id.clone(),
                name: entry.voice_name.clone(),
                kind,
                vid: Some(vid.clone()),
                lang: Some(entry.language.clone()),
                desc: None,
                extra: Vec::new(),
            });
            Some(id)
        }
    } else {
        None
    };

    let clip_id = project.next_clip_id();
    let relative = format!("assets/{clip_id}.wav");
    fs::copy(&entry.path, dir.join(&relative))
        .map_err(|err| format!("No pude copiar el audio al proyecto: {err}"))?;
    project.clips.push(Clip {
        id: clip_id,
        file: relative,
        duration: entry.duration as f64,
        sample_rate: 24_000,
        channels: 1,
        origin: Some("history".to_string()),
        voice: voice_ref,
        name: Some(entry.voice_name.clone()),
        text: Some(entry.text.clone()),
        language: Some(entry.language.clone()),
        mode: Some(entry.mode.clone()),
        steps: Some(entry.num_steps),
        guidance: Some(entry.guidance_scale),
        extra: Vec::new(),
    });
    write_project(&path, project)
}

fn project_language(result_language: &str, requested: &str) -> String {
    let result = result_language.trim();
    if result.is_empty() || result.eq_ignore_ascii_case("none") {
        requested.to_string()
    } else {
        result_language.to_string()
    }
}

fn clip_title(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut title: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        title.push('…');
    }
    if title.is_empty() {
        "Audio generado".to_string()
    } else {
        title
    }
}

pub async fn generate_audio(
    app: &AppHandle,
    engine_inner: &engine::EngineInner,
    path: &Path,
    request: SynthRequest,
    meta: SynthMeta,
) -> Result<ProjectData, String> {
    if request.text.trim().is_empty() {
        return Err("Escribe el texto que quieres generar.".to_string());
    }
    // No meta: generated project audio must not be written to global history.
    let result = engine::synthesize(app, engine_inner, request.clone(), None).await?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(result.audio_b64.as_bytes())
        .map_err(|err| format!("El motor devolvió un audio inválido: {err}"))?;
    if bytes.is_empty() {
        return Err("El motor devolvió un audio vacío.".to_string());
    }

    let (path, mut project) = load(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?
        .to_path_buf();
    fs::create_dir_all(dir.join("assets")).map_err(|err| format!("No pude crear assets: {err}"))?;
    let clip_id = project.next_clip_id();
    let relative = format!("assets/{clip_id}.wav");
    fs::write(dir.join(&relative), &bytes)
        .map_err(|err| format!("No pude guardar el audio generado: {err}"))?;

    let profile = meta.voice_id.as_ref().and_then(|vid| {
        voices::list(app)
            .ok()?
            .into_iter()
            .find(|voice| &voice.id == vid)
    });
    let voice_ref = if let Some(vid) = meta.voice_id.as_ref() {
        if let Some(existing) = project
            .voices
            .iter()
            .find(|voice| voice.vid.as_deref() == Some(vid))
        {
            Some(existing.id.clone())
        } else {
            let kind = profile
                .as_ref()
                .map(|voice| {
                    if voice.is_designed() {
                        PlfaVoiceKind::Designed
                    } else {
                        PlfaVoiceKind::Cloned
                    }
                })
                .unwrap_or(PlfaVoiceKind::Cloned);
            let name = meta
                .voice_name
                .clone()
                .or_else(|| profile.as_ref().map(|voice| voice.name.clone()))
                .unwrap_or_else(|| "Voz".to_string());
            let id = project.next_voice_id();
            project.voices.push(PlfaVoice {
                id: id.clone(),
                name,
                kind,
                vid: Some(vid.clone()),
                lang: Some(request.language.clone()),
                desc: profile.as_ref().and_then(|voice| voice.instruct.clone()),
                extra: Vec::new(),
            });
            Some(id)
        }
    } else {
        None
    };

    let mode = meta
        .mode
        .clone()
        .filter(|mode| !mode.trim().is_empty())
        .unwrap_or_else(|| {
            if profile
                .as_ref()
                .map(|voice| voice.is_designed())
                .unwrap_or(false)
            {
                "design".to_string()
            } else {
                "create".to_string()
            }
        });
    let language = project_language(&result.language, &request.language);
    project.clips.push(Clip {
        id: clip_id,
        file: relative.clone(),
        duration: result.duration as f64,
        sample_rate: result.sample_rate,
        channels: 1,
        origin: Some("generated".to_string()),
        voice: voice_ref,
        name: Some(clip_title(&request.text)),
        text: Some(request.text.clone()),
        language: Some(language),
        mode: Some(mode),
        steps: Some(result.num_steps),
        guidance: Some(request.guidance_scale),
        extra: Vec::new(),
    });
    match write_project(&path, project) {
        Ok(data) => Ok(data),
        Err(err) => {
            let _ = fs::remove_file(dir.join(&relative));
            Err(err)
        }
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn add_media_to_lane(path: &Path, clip_id: &str, lane_id: &str) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    let clip = project
        .clips
        .iter()
        .find(|clip| clip.id == clip_id)
        .cloned()
        .ok_or_else(|| "No encontré ese audio en Media.".to_string())?;
    if !project.lanes.iter().any(|lane| lane.id == lane_id) {
        return Err("No encontré ese canal.".to_string());
    }
    let start = round2(project.lane_end(lane_id));
    let duration = round2(clip.duration);
    let is_voice = clip.voice.is_some() && clip.text.is_some();
    let track = if is_voice {
        TrackType::Vox
    } else {
        TrackType::Aud
    };
    let mut fields = Vec::new();
    if let Some(voice) = &clip.voice {
        if is_voice {
            fields.push(("spk".to_string(), voice.clone()));
        }
    }
    if let Some(text) = &clip.text {
        fields.push(("text".to_string(), text.clone()));
    }
    if let Some(steps) = clip.steps {
        fields.push(("steps".to_string(), steps.to_string()));
    }
    if let Some(guidance) = clip.guidance {
        fields.push(("guidance".to_string(), format!("{guidance:.2}")));
    }
    project.entries.push(Entry {
        in_point: start,
        out_point: round2(start + duration),
        track,
        lane: Some(lane_id.to_string()),
        raw: Some(RawRef {
            clip_id: clip.id.clone(),
            in_point: 0.0,
            out_point: duration,
        }),
        gain: 1.0,
        fade_in: 0.0,
        fade_out: 0.0,
        name: clip.name.clone().or_else(|| {
            Path::new(&clip.file)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
        }),
        note: None,
        fields,
    });
    write_project(&path, project)
}

pub fn remove_media(path: &Path, clip_id: &str) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    if project.entries.iter().any(|entry| {
        entry
            .raw
            .as_ref()
            .map(|raw| raw.clip_id == clip_id)
            .unwrap_or(false)
    }) {
        return Err("Ese audio está en el timeline; quítalo antes de borrarlo.".to_string());
    }
    let index = project
        .clips
        .iter()
        .position(|clip| clip.id == clip_id)
        .ok_or_else(|| "No encontré ese audio en Media.".to_string())?;
    let clip = project.clips.remove(index);
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?;
    let asset = dir.join(&clip.file);
    if asset.starts_with(dir) {
        let _ = fs::remove_file(asset);
    }
    write_project(&path, project)
}

pub fn project_audio(path: &Path, clip_id: &str) -> Result<String, String> {
    let (path, project) = load(path)?;
    let clip = project
        .clips
        .iter()
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| "No encontré ese audio en Media.".to_string())?;
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?;
    let asset = dir.join(&clip.file);
    if !asset.starts_with(dir) {
        return Err("Ruta de audio inválida.".to_string());
    }
    let bytes = fs::read(asset).map_err(|err| format!("No pude leer el audio: {err}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[allow(clippy::too_many_arguments)]
pub fn update_entry(
    path: &Path,
    entry_index: usize,
    in_point: Option<f64>,
    out_point: Option<f64>,
    lane_id: Option<String>,
    gain: Option<f32>,
    fade_in: Option<f32>,
    fade_out: Option<f32>,
) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    project
        .update_entry(
            entry_index,
            in_point,
            out_point,
            lane_id,
            gain,
            fade_in,
            fade_out,
        )
        .map_err(|err| format!("No pude editar el clip: {err}"))?;
    write_project(&path, project)
}

pub fn split_entry(path: &Path, entry_index: usize, at: f64) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    project
        .split_entry(entry_index, at)
        .map_err(|err| format!("No pude dividir el clip: {err}"))?;
    write_project(&path, project)
}

pub fn remove_entry(path: &Path, entry_index: usize) -> Result<ProjectData, String> {
    let (path, mut project) = load(path)?;
    project
        .remove_entry(entry_index)
        .map_err(|err| format!("No pude quitar el clip: {err}"))?;
    write_project(&path, project)
}

fn render_mix(path: &Path, project: &PlfaProject) -> Result<String, String> {
    let dir = path
        .parent()
        .ok_or_else(|| "Proyecto sin carpeta.".to_string())?;
    let duration = project
        .entries
        .iter()
        .filter(|entry| entry.track.is_audio())
        .map(|entry| entry.out_point)
        .fold(0.0f64, f64::max);
    if duration <= 0.0 {
        return Err("Añade audio al timeline para escuchar el proyecto.".to_string());
    }

    let mut sources = Vec::new();
    for entry in &project.entries {
        if !entry.track.is_audio() {
            continue;
        }
        let Some(lane_id) = entry.lane.as_deref() else {
            continue;
        };
        let Some(lane) = project.lanes.iter().find(|lane| lane.id == lane_id) else {
            continue;
        };
        if lane.mute {
            continue;
        }
        let Some(raw) = entry.raw.as_ref() else {
            continue;
        };
        let Some(clip) = project.clips.iter().find(|clip| clip.id == raw.clip_id) else {
            continue;
        };
        let asset = dir.join(&clip.file);
        if !asset.starts_with(dir) {
            return Err("Ruta de audio inválida en el proyecto.".to_string());
        }
        let pcm = audio::read_wav(&asset)?;
        sources.push(audio::MixSource {
            audio: pcm,
            start: entry.in_point,
            source_in: raw.in_point,
            source_out: raw.out_point,
            gain: entry.gain * lane.gain,
            fade_in: entry.fade_in,
            fade_out: entry.fade_out,
        });
    }
    if sources.is_empty() {
        return Err("Todos los canales están silenciados.".to_string());
    }
    let samples = audio::mix_sources(project.sample_rate, project.channels, duration, &sources)?;
    let wav = audio::wav_bytes(&samples, project.sample_rate, project.channels);
    Ok(base64::engine::general_purpose::STANDARD.encode(wav))
}

pub fn preview(path: &Path) -> Result<String, String> {
    let (path, project) = load(path)?;
    render_mix(&path, &project)
}

pub fn export_mix(app: &AppHandle, path: &Path) -> Result<String, String> {
    let (path, project) = load(path)?;
    let title = project_name(&project);
    let dir = settings::export_target(app)?;
    let audio_b64 = render_mix(&path, &project)?;
    audio::export_wav(&audio_b64, &title, &dir).map(|path| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_missing_engine_language() {
        assert_eq!(project_language("None", "auto"), "auto");
        assert_eq!(project_language(" none ", "es"), "es");
        assert_eq!(project_language("", "auto"), "auto");
        assert_eq!(project_language("en", "auto"), "en");
    }

    #[test]
    fn clips_titles_to_sixty_chars() {
        assert_eq!(clip_title("  Hola mundo  "), "Hola mundo");
        let long = "a".repeat(80);
        let title = clip_title(&long);
        assert_eq!(title.chars().count(), 61);
        assert!(title.ends_with('…'));
    }
}
