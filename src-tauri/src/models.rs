use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use futures_util::StreamExt;
use lukuma_core::{
    DownloadProgress, ModelState, ModelStatus, ASR_APPROX_BYTES, ASR_FILES, ASR_ID, ASR_LICENSE,
    ASR_NAME, ASR_REPO, MODEL_APPROX_BYTES, MODEL_FILES, MODEL_ID, MODEL_LICENSE, MODEL_NAME,
    MODEL_REPO,
};
use reqwest::header::RANGE;
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::settings;

#[derive(Clone, Copy)]
struct ModelSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    license: &'static str,
    repo: &'static str,
    files: &'static [&'static str],
    approx_bytes: u64,
    dir_name: &'static str,
}

fn tts_spec() -> ModelSpec {
    ModelSpec {
        id: MODEL_ID,
        name: MODEL_NAME,
        description: "Clonación y diseño de voz · MLX bf16",
        license: MODEL_LICENSE,
        repo: MODEL_REPO,
        files: &MODEL_FILES,
        approx_bytes: MODEL_APPROX_BYTES,
        dir_name: "OmniVoice-bf16",
    }
}

fn asr_spec() -> ModelSpec {
    ModelSpec {
        id: ASR_ID,
        name: ASR_NAME,
        description: "Transcripción automática · MLX 8-bit",
        license: ASR_LICENSE,
        repo: ASR_REPO,
        files: &ASR_FILES,
        approx_bytes: ASR_APPROX_BYTES,
        dir_name: "Qwen3-ASR-0.6B-8bit",
    }
}

pub fn hf_cache_dir() -> PathBuf {
    if let Ok(path) = env::var("HF_HUB_CACHE") {
        return PathBuf::from(path);
    }
    if let Ok(home) = env::var("HF_HOME") {
        return PathBuf::from(home).join("hub");
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".cache/huggingface/hub")
}

fn repo_cache_name(repo: &str) -> String {
    format!("models--{}", repo.replace('/', "--"))
}

fn verify_files(path: &Path, files: &[&str]) -> bool {
    files.iter().all(|file| path.join(file).is_file())
}

pub fn verify_model_dir(path: &Path) -> bool {
    verify_files(path, &MODEL_FILES)
}

pub fn verify_asr_dir(path: &Path) -> bool {
    verify_files(path, &ASR_FILES)
}

fn copy_dir(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target)
        .map_err(|err| format!("No pude crear {}: {err}", target.display()))?;
    for entry in
        fs::read_dir(source).map_err(|err| format!("No pude leer {}: {err}", source.display()))?
    {
        let entry = entry.map_err(|err| format!("No pude leer {}: {err}", source.display()))?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to)
                .map_err(|err| format!("No pude copiar {}: {err}", from.display()))?;
        }
    }
    Ok(())
}

pub fn import_pack(app: &AppHandle, kind: &str, source: &Path) -> Result<PathBuf, String> {
    let spec = match kind {
        "asr" => asr_spec(),
        "tts" => tts_spec(),
        _ => return Err("Tipo de pack no válido.".to_string()),
    };
    if !source.is_dir() {
        return Err("El pack debe ser una carpeta.".to_string());
    }
    let missing = spec
        .files
        .iter()
        .filter(|file| !source.join(file).is_file())
        .copied()
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "El pack no contiene los archivos esperados: {}.",
            missing.join(", ")
        ));
    }
    let destination = destination_for(app, &spec)?;
    if destination.exists() {
        return Err(
            "Ya hay un pack gestionado para este modelo. Quítalo antes de importar otro."
                .to_string(),
        );
    }
    let temp = destination.with_extension("importing");
    let _ = fs::remove_dir_all(&temp);
    if let Err(err) = copy_dir(source, &temp) {
        let _ = fs::remove_dir_all(&temp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp, &destination) {
        let _ = fs::remove_dir_all(&temp);
        return Err(format!("No pude activar el pack importado: {err}"));
    }
    Ok(destination)
}

fn dir_size_for(path: &Path, files: &[&str]) -> u64 {
    files
        .iter()
        .filter_map(|file| fs::metadata(path.join(file)).ok())
        .map(|meta| meta.len())
        .sum()
}

fn find_cached(repo: &str, files: &[&str]) -> Option<PathBuf> {
    let snapshots = hf_cache_dir().join(repo_cache_name(repo)).join("snapshots");
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(snapshots).ok()?.flatten() {
        let path = entry.path();
        if !path.is_dir() || !verify_files(&path, files) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best
            .as_ref()
            .map(|(time, _)| modified > *time)
            .unwrap_or(true)
        {
            best = Some((modified, path));
        }
    }
    best.map(|(_, path)| path)
}

pub fn find_cached_model() -> Option<PathBuf> {
    find_cached(MODEL_REPO, &MODEL_FILES)
}

pub fn find_cached_asr() -> Option<PathBuf> {
    find_cached(ASR_REPO, &ASR_FILES)
}

fn status_for(spec: &ModelSpec, model_path: Option<&str>, models_dir: &Path) -> ModelStatus {
    let mut path = None;
    let mut state = ModelState::Missing;
    let mut size_bytes = spec.approx_bytes;
    let mut error = None;

    if let Some(saved) = model_path {
        let saved = PathBuf::from(saved);
        if verify_files(&saved, spec.files) {
            size_bytes = dir_size_for(&saved, spec.files);
            state = if saved.starts_with(models_dir) {
                ModelState::Installed
            } else {
                ModelState::Cached
            };
            path = Some(saved.display().to_string());
        } else {
            error = Some("La ruta guardada no contiene un modelo completo.".to_string());
        }
    }

    if path.is_none() {
        if let Some(cached) = find_cached(spec.repo, spec.files) {
            size_bytes = dir_size_for(&cached, spec.files);
            state = ModelState::Cached;
            path = Some(cached.display().to_string());
        }
    }

    ModelStatus {
        id: spec.id.to_string(),
        name: spec.name.to_string(),
        description: spec.description.to_string(),
        license: spec.license.to_string(),
        size_bytes,
        state,
        path,
        error,
    }
}

pub fn status(model_path: Option<&str>, models_dir: &Path) -> ModelStatus {
    status_for(&tts_spec(), model_path, models_dir)
}

pub fn asr_status(model_path: Option<&str>, models_dir: &Path) -> ModelStatus {
    status_for(&asr_spec(), model_path, models_dir)
}

fn destination_for(app: &AppHandle, spec: &ModelSpec) -> Result<PathBuf, String> {
    Ok(settings::models_dir(app)?.join(spec.dir_name))
}

pub fn asr_destination(app: &AppHandle) -> Result<PathBuf, String> {
    destination_for(app, &asr_spec())
}

#[allow(clippy::too_many_arguments)]
fn set_progress(
    progress: &Mutex<DownloadProgress>,
    model_id: &str,
    active: bool,
    file: &str,
    downloaded: u64,
    total: u64,
    status: &str,
    error: Option<String>,
) {
    let mut value = progress.lock().expect("download progress lock");
    value.active = active;
    value.model_id = model_id.to_string();
    value.file = file.to_string();
    value.downloaded_bytes = downloaded;
    value.total_bytes = total;
    value.percent = if total == 0 {
        0.0
    } else {
        ((downloaded as f64 / total as f64) * 100.0).min(100.0) as f32
    };
    value.status = status.to_string();
    value.error = error;
}

/// Descarga un modelo MLX a la carpeta gestionada por la app.
/// Reanuda archivos `.part`, valida tamaños y verifica SHA-256.
#[derive(Deserialize)]
struct HfLfs {
    sha256: String,
    size: u64,
}

#[derive(Deserialize)]
struct HfSibling {
    rfilename: String,
    size: Option<u64>,
    lfs: Option<HfLfs>,
}

#[derive(Deserialize)]
struct HfModel {
    siblings: Vec<HfSibling>,
}

async fn fetch_checksums(client: &Client, repo: &str) -> HashMap<String, (u64, Option<String>)> {
    let mut map = HashMap::new();
    let url = format!("https://huggingface.co/api/models/{repo}?blobs=true");
    let Ok(response) = client.get(url).send().await else {
        return map;
    };
    let Ok(model) = response.json::<HfModel>().await else {
        return map;
    };
    for sibling in model.siblings {
        let size = sibling
            .lfs
            .as_ref()
            .map(|lfs| lfs.size)
            .or(sibling.size)
            .unwrap_or(0);
        let sha = sibling.lfs.map(|lfs| lfs.sha256);
        map.insert(sibling.rfilename, (size, sha));
    }
    map
}

async fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|err| format!("No pude abrir {} para verificar: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|err| format!("No pude leer {} para verificar: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub async fn download_model(
    app: &AppHandle,
    progress: &Mutex<DownloadProgress>,
) -> Result<PathBuf, String> {
    download_spec(app, progress, tts_spec()).await
}

pub async fn download_asr(
    app: &AppHandle,
    progress: &Mutex<DownloadProgress>,
) -> Result<PathBuf, String> {
    download_spec(app, progress, asr_spec()).await
}

async fn download_spec(
    app: &AppHandle,
    progress: &Mutex<DownloadProgress>,
    spec: ModelSpec,
) -> Result<PathBuf, String> {
    if progress.lock().expect("download lock").active {
        return Err("Ya hay una descarga en curso.".to_string());
    }
    let result = download_spec_inner(app, progress, spec).await;
    if let Err(error) = &result {
        let (file, downloaded, total) = {
            let value = progress.lock().expect("download progress lock");
            (
                value.file.clone(),
                value.downloaded_bytes,
                value.total_bytes,
            )
        };
        set_progress(
            progress,
            spec.id,
            false,
            &file,
            downloaded,
            total,
            "error",
            Some(error.clone()),
        );
    }
    result
}

async fn download_spec_inner(
    app: &AppHandle,
    progress: &Mutex<DownloadProgress>,
    spec: ModelSpec,
) -> Result<PathBuf, String> {
    if progress.lock().expect("download lock").active {
        return Err("Ya hay una descarga en curso.".to_string());
    }
    if !settings::terms_accepted(&settings::load(app)) {
        return Err("Debes aceptar los términos antes de descargar el modelo.".to_string());
    }

    let dest = destination_for(app, &spec)?;
    if verify_files(&dest, spec.files) {
        set_progress(progress, spec.id, false, "", 0, 0, "done", None);
        return Ok(dest);
    }
    fs::create_dir_all(&dest).map_err(|err| format!("No pude crear {}: {err}", dest.display()))?;

    let client = Client::builder()
        .user_agent("LukumaVoiceCreator/0.1")
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|err| format!("No pude crear el cliente HTTP: {err}"))?;

    struct Plan {
        relative: String,
        url: String,
        size: u64,
        sha256: Option<String>,
    }

    let checksums = fetch_checksums(&client, spec.repo).await;
    let mut plans = Vec::with_capacity(spec.files.len());
    for file in spec.files {
        let url = format!("https://huggingface.co/{}/resolve/main/{file}", spec.repo);
        let (size, sha256) = if let Some((size, sha)) = checksums.get(*file) {
            (*size, sha.clone())
        } else {
            let size = client
                .head(&url)
                .send()
                .await
                .ok()
                .and_then(|response| response.content_length())
                .unwrap_or(0);
            (size, None)
        };
        plans.push(Plan {
            relative: file.to_string(),
            url,
            size,
            sha256,
        });
    }

    let remote_total: u64 = plans.iter().map(|plan| plan.size).sum();
    let total = if remote_total < 100_000_000 {
        spec.approx_bytes
    } else {
        remote_total
    };

    set_progress(progress, spec.id, true, "", 0, total, "downloading", None);
    let mut downloaded: u64 = 0;

    for plan in &plans {
        let target = dest.join(&plan.relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("No pude crear {}: {err}", parent.display()))?;
        }

        if let Ok(meta) = fs::metadata(&target) {
            if plan.size > 0 && meta.len() == plan.size {
                downloaded = downloaded.saturating_add(meta.len());
                set_progress(
                    progress,
                    spec.id,
                    true,
                    &plan.relative,
                    downloaded,
                    total,
                    "downloading",
                    None,
                );
                continue;
            }
        }

        let part = target.with_file_name(format!(
            "{}.part",
            target.file_name().unwrap_or_default().to_string_lossy()
        ));
        let mut resume_from = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);

        let mut request = client.get(&plan.url);
        if resume_from > 0 {
            request = request.header(RANGE, format!("bytes={resume_from}-"));
        }
        let response = request
            .send()
            .await
            .map_err(|err| format!("No pude descargar {}: {err}", plan.relative))?;
        let status = response.status();

        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            if plan.size > 0 && resume_from >= plan.size {
                fs::rename(&part, &target)
                    .map_err(|err| format!("No pude finalizar {}: {err}", plan.relative))?;
                downloaded = downloaded.saturating_add(plan.size);
                continue;
            }
            let _ = fs::remove_file(&part);
            return Err(format!(
                "El servidor rechazó reanudar {}. Reintenta la descarga.",
                plan.relative
            ));
        }
        if !status.is_success() {
            return Err(format!(
                "Descarga de {} falló con HTTP {}.",
                plan.relative, status
            ));
        }

        let append = status == StatusCode::PARTIAL_CONTENT && resume_from > 0;
        if !append {
            resume_from = 0;
        }
        downloaded = downloaded.saturating_add(resume_from);
        set_progress(
            progress,
            spec.id,
            true,
            &plan.relative,
            downloaded,
            total,
            "downloading",
            None,
        );

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&part)
            .await
            .map_err(|err| format!("No pude abrir {}: {err}", part.display()))?;

        let mut stream = response.bytes_stream();
        let mut last_update = std::time::Instant::now();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|err| format!("Error de red en {}: {err}", plan.relative))?;
            file.write_all(&chunk)
                .await
                .map_err(|err| format!("No pude escribir {}: {err}", part.display()))?;
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if last_update.elapsed() >= Duration::from_millis(250) {
                set_progress(
                    progress,
                    spec.id,
                    true,
                    &plan.relative,
                    downloaded,
                    total,
                    "downloading",
                    None,
                );
                last_update = std::time::Instant::now();
            }
        }
        file.flush()
            .await
            .map_err(|err| format!("No pude cerrar {}: {err}", part.display()))?;
        drop(file);

        if plan.size > 0 {
            let written = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
            if written != plan.size {
                return Err(format!(
                    "{} se descargó incompleto ({} de {} bytes). Reintenta.",
                    plan.relative, written, plan.size
                ));
            }
        }

        tokio::fs::rename(&part, &target)
            .await
            .map_err(|err| format!("No pude finalizar {}: {err}", plan.relative))?;
    }

    set_progress(
        progress,
        spec.id,
        false,
        "",
        downloaded,
        total,
        "verifying",
        None,
    );
    for plan in &plans {
        let Some(expected) = plan.sha256.as_deref() else {
            continue;
        };
        let target = dest.join(&plan.relative);
        let actual = sha256_file(&target).await?;
        if actual != expected {
            let _ = fs::remove_file(&target);
            let error = format!(
                "Checksum inválido en {}. Se borró para reintentar.",
                plan.relative
            );
            set_progress(
                progress,
                spec.id,
                false,
                "",
                downloaded,
                total,
                "error",
                Some(error.clone()),
            );
            return Err(error);
        }
    }

    if !verify_files(&dest, spec.files) {
        let error = "Faltan archivos del modelo después de la descarga.".to_string();
        set_progress(
            progress,
            spec.id,
            false,
            "",
            downloaded,
            total,
            "error",
            Some(error.clone()),
        );
        return Err(error);
    }

    set_progress(
        progress, spec.id, false, "", downloaded, total, "done", None,
    );
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_model(dir: &Path) {
        for file in MODEL_FILES {
            let path = dir.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, b"x").unwrap();
        }
    }

    fn write_fake_asr(dir: &Path) {
        for file in ASR_FILES {
            let path = dir.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, b"x").unwrap();
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        env::temp_dir().join(format!("lukuma-{label}-{nanos}"))
    }

    #[test]
    fn copies_nested_pack_directories() {
        let base = temp_dir("copy");
        let source = base.join("source");
        let target = base.join("target");
        fs::create_dir_all(source.join("audio_tokenizer")).unwrap();
        fs::write(source.join("config.json"), b"config").unwrap();
        fs::write(source.join("audio_tokenizer/model.safetensors"), b"weights").unwrap();
        copy_dir(&source, &target).unwrap();
        assert_eq!(fs::read(target.join("config.json")).unwrap(), b"config");
        assert_eq!(
            fs::read(target.join("audio_tokenizer/model.safetensors")).unwrap(),
            b"weights"
        );
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn verifies_a_complete_model_directory() {
        let base = temp_dir("verify");
        let model = base.join("model");
        fs::create_dir_all(&model).unwrap();
        write_fake_model(&model);
        assert!(verify_model_dir(&model));
        assert_eq!(dir_size_for(&model, &MODEL_FILES), MODEL_FILES.len() as u64);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn verifies_asr_and_reports_its_status() {
        let base = temp_dir("asr");
        let model = base.join("asr");
        fs::create_dir_all(&model).unwrap();
        write_fake_asr(&model);
        assert!(verify_asr_dir(&model));
        assert!(!verify_model_dir(&model));

        let managed = base.join("managed");
        fs::create_dir_all(&managed).unwrap();
        let status = asr_status(Some(model.to_str().unwrap()), &managed);
        assert_eq!(status.id, ASR_ID);
        assert_eq!(status.license, ASR_LICENSE);
        assert!(status.is_ready());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn detects_cached_vs_managed_paths() {
        let base = temp_dir("status");
        let model = base.join("model");
        fs::create_dir_all(&model).unwrap();
        write_fake_model(&model);
        let managed = base.join("managed");
        fs::create_dir_all(&managed).unwrap();

        let cached = status(Some(model.to_str().unwrap()), &managed);
        assert_eq!(cached.state, ModelState::Cached);
        assert!(cached.is_ready());

        let managed_model = managed.join("OmniVoice-bf16");
        fs::create_dir_all(&managed_model).unwrap();
        write_fake_model(&managed_model);
        let installed = status(Some(managed_model.to_str().unwrap()), &managed);
        assert_eq!(installed.state, ModelState::Installed);
        assert!(installed.is_ready());

        fs::remove_dir_all(&base).unwrap();
    }
}
