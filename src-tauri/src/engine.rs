use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use lukuma_core::{EngineState, EngineStatus, SynthMeta, SynthRequest, SynthResult};
use tauri::AppHandle;

use crate::models;
use crate::settings;

const ENGINE_PACK_DIR: &str = "engine";

#[derive(Debug, serde::Deserialize)]
struct PreparedVoice {
    audio_b64: String,
    duration: f32,
    transcript: String,
}

#[derive(Debug, serde::Deserialize)]
struct NormalizedAudio {
    audio_b64: String,
    duration: f32,
    sample_rate: u32,
}

pub struct EngineInner {
    pub child: Mutex<Option<Child>>,
    pub port: Mutex<Option<u16>>,
    pub status: Mutex<EngineStatus>,
}

impl Default for EngineInner {
    fn default() -> Self {
        Self {
            child: Mutex::new(None),
            port: Mutex::new(None),
            status: Mutex::new(EngineStatus {
                state: EngineState::Stopped,
                backend: "MLX".to_string(),
                device: "Apple Silicon".to_string(),
                message: "Motor detenido".to_string(),
            }),
        }
    }
}

fn set_status(inner: &EngineInner, state: EngineState, message: impl Into<String>) {
    let mut status = inner.status.lock().expect("engine status lock");
    status.state = state;
    status.message = message.into();
    status.backend = "MLX".to_string();
    status.device = "Apple Silicon".to_string();
}

fn app_engine_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings::app_data_dir(app)?.join(ENGINE_PACK_DIR))
}

fn log_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = settings::app_data_dir(app)?.join("logs");
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;
    Ok(dir.join("engine.log"))
}

fn find_python(app: &AppHandle) -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("LUKUMA_ENGINE_PYTHON") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    let engine = app_engine_dir(app).ok()?;
    for candidate in ["bin/python", "venv/bin/python", ".venv/bin/python"] {
        let path = engine.join(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    // Development fallback: the MLX environment used for the spike.
    let dev = PathBuf::from("/tmp/mlx-omni/bin/python");
    dev.is_file().then_some(dev)
}

fn find_server(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(engine) = app_engine_dir(app) {
        let path = engine.join("server.py");
        if path.is_file() {
            return Some(path);
        }
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("engine")
        .join("server.py");
    repo.is_file().then_some(repo)
}

fn current_model(app: &AppHandle) -> Option<PathBuf> {
    let settings = settings::load(app);
    if let Some(path) = settings.model_path {
        let path = PathBuf::from(path);
        if models::verify_model_dir(&path) {
            return Some(path);
        }
    }
    models::find_cached_model()
}

fn current_asr(app: &AppHandle) -> Option<PathBuf> {
    let settings = settings::load(app);
    if let Some(path) = settings.asr_path {
        let path = PathBuf::from(path);
        if models::verify_asr_dir(&path) {
            return Some(path);
        }
    }
    models::find_cached_asr()
}

fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|err| format!("No pude reservar un puerto local: {err}"))?;
    listener
        .local_addr()
        .map(|addr| addr.port())
        .map_err(|err| format!("No pude leer el puerto local: {err}"))
}

fn stop_child(inner: &EngineInner) {
    if let Some(mut child) = inner.child.lock().expect("engine child lock").take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    *inner.port.lock().expect("engine port lock") = None;
}

pub fn stop(inner: &EngineInner) {
    stop_child(inner);
    set_status(inner, EngineState::Stopped, "Motor detenido");
}

pub fn refresh(app: &AppHandle, inner: &EngineInner) -> EngineStatus {
    let _ = app;
    let mut child_guard = inner.child.lock().expect("engine child lock");
    let mut status = inner.status.lock().expect("engine status lock");

    if let Some(child) = child_guard.as_mut() {
        match child.try_wait() {
            Ok(Some(code)) => {
                status.state = EngineState::Error;
                status.message =
                    format!("El motor terminó (código {code}). Revisa los logs en Ajustes.");
                *child_guard = None;
                *inner.port.lock().expect("engine port lock") = None;
            }
            Ok(None) => {
                if matches!(status.state, EngineState::Starting | EngineState::Stopped) {
                    if let Some(port) = *inner.port.lock().expect("engine port lock") {
                        let addr = SocketAddr::from(([127, 0, 0, 1], port));
                        if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
                            status.state = EngineState::Ready;
                            status.message = "Motor MLX listo".to_string();
                        } else if status.state == EngineState::Stopped {
                            status.state = EngineState::Starting;
                            status.message = "Cargando modelo MLX…".to_string();
                        }
                    }
                }
            }
            Err(err) => {
                status.state = EngineState::Error;
                status.message = format!("No pude consultar el motor: {err}");
            }
        }
    }

    status.clone()
}

pub fn start(app: &AppHandle, inner: &EngineInner) -> Result<EngineStatus, String> {
    {
        let mut child = inner.child.lock().expect("engine child lock");
        if let Some(existing) = child.as_mut() {
            if existing.try_wait().ok().flatten().is_none() {
                drop(child);
                return Ok(refresh(app, inner));
            }
        }
        *child = None;
    }
    stop_child(inner);

    let python = find_python(app).ok_or_else(|| "No encontré el engine pack MLX.".to_string())?;
    let server = find_server(app).ok_or_else(|| "No encontré engine/server.py.".to_string())?;
    let model =
        current_model(app).ok_or_else(|| "No hay un modelo OmniVoice instalado.".to_string())?;
    let port = free_port()?;

    let log = log_path(app)?;
    let stdout = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .map_err(|err| format!("No pude abrir {}: {err}", log.display()))?;
    let stderr = stdout
        .try_clone()
        .map_err(|err| format!("No pude duplicar el log: {err}"))?;

    let mut command = Command::new(&python);
    command
        .arg(&server)
        .arg("--model")
        .arg(&model)
        .arg("--port")
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    if let Some(parent) = server.parent() {
        command.current_dir(parent);
    }
    if let Some(asr) = current_asr(app) {
        command.arg("--asr").arg(asr);
    }

    set_status(inner, EngineState::Starting, "Cargando modelo MLX…");
    match command.spawn() {
        Ok(child) => {
            *inner.child.lock().expect("engine child lock") = Some(child);
            *inner.port.lock().expect("engine port lock") = Some(port);
            Ok(refresh(app, inner))
        }
        Err(err) => {
            set_status(
                inner,
                EngineState::Error,
                format!("No pude iniciar el motor: {err}"),
            );
            Err(format!("No pude iniciar el motor: {err}"))
        }
    }
}

pub fn restart(app: &AppHandle, inner: &EngineInner) -> Result<EngineStatus, String> {
    stop(inner);
    start(app, inner)
}

async fn ensure_ready(app: &AppHandle, inner: &EngineInner) -> Result<u16, String> {
    let current = refresh(app, inner);
    if current.state != EngineState::Ready {
        if matches!(current.state, EngineState::Stopped | EngineState::Error) {
            let _ = start(app, inner);
        }
        let mut ready = false;
        for _ in 0..240 {
            let status = refresh(app, inner);
            match status.state {
                EngineState::Ready => {
                    ready = true;
                    break;
                }
                EngineState::Error => return Err(status.message),
                _ => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
        if !ready {
            set_status(
                inner,
                EngineState::Error,
                "El motor no respondió a tiempo. Revisa los logs.",
            );
            return Err("El motor no respondió a tiempo. Revisa los logs.".to_string());
        }
    }

    let port = *inner.port.lock().expect("engine port lock");
    port.ok_or_else(|| "El motor no expuso un puerto local.".to_string())
}

pub async fn prepare_voice(
    app: &AppHandle,
    inner: &EngineInner,
    request: &lukuma_core::CreateVoiceRequest,
) -> Result<(Vec<u8>, f32, String), String> {
    let port = ensure_ready(app, inner).await?;
    set_status(inner, EngineState::Generating, "Preparando la voz…");

    let payload = serde_json::json!({
        "audio_b64": request.audio_b64,
        "filename": request.filename,
        "language": request.language,
        "ref_text": request.ref_text,
    });
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(900))
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("No pude crear el cliente HTTP: {err}"));
        }
    };

    let response = client
        .post(format!("http://127.0.0.1:{port}/voice/prepare"))
        .json(&payload)
        .send()
        .await;

    let prepared = match response {
        Ok(response) if response.status().is_success() => {
            match response.json::<PreparedVoice>().await {
                Ok(prepared) => prepared,
                Err(err) => {
                    set_status(inner, EngineState::Ready, "Motor MLX listo");
                    return Err(format!("Respuesta inválida del motor: {err}"));
                }
            }
        }
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("El motor devolvió HTTP {status}: {body}"));
        }
        Err(err) => {
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("No pude conectar con el motor: {err}"));
        }
    };

    use base64::Engine as _;
    let bytes =
        match base64::engine::general_purpose::STANDARD.decode(prepared.audio_b64.as_bytes()) {
            Ok(bytes) => bytes,
            Err(err) => {
                set_status(inner, EngineState::Ready, "Motor MLX listo");
                return Err(format!("El motor devolvió un audio inválido: {err}"));
            }
        };
    set_status(inner, EngineState::Ready, "Motor MLX listo");
    Ok((bytes, prepared.duration, prepared.transcript))
}

pub async fn normalize_audio(
    app: &AppHandle,
    inner: &EngineInner,
    audio_b64: &str,
    filename: &str,
) -> Result<(Vec<u8>, f32, u32), String> {
    let port = ensure_ready(app, inner).await?;
    set_status(inner, EngineState::Generating, "Normalizando audio…");

    let payload = serde_json::json!({
        "audio_b64": audio_b64,
        "filename": filename,
    });
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("No pude crear el cliente HTTP: {err}"));
        }
    };

    let response = client
        .post(format!("http://127.0.0.1:{port}/audio/normalize"))
        .json(&payload)
        .send()
        .await;

    let normalized = match response {
        Ok(response) if response.status().is_success() => {
            match response.json::<NormalizedAudio>().await {
                Ok(normalized) => normalized,
                Err(err) => {
                    set_status(inner, EngineState::Ready, "Motor MLX listo");
                    return Err(format!("Respuesta inválida del motor: {err}"));
                }
            }
        }
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("El motor devolvió HTTP {status}: {body}"));
        }
        Err(err) => {
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("No pude conectar con el motor: {err}"));
        }
    };

    use base64::Engine as _;
    let bytes =
        match base64::engine::general_purpose::STANDARD.decode(normalized.audio_b64.as_bytes()) {
            Ok(bytes) => bytes,
            Err(err) => {
                set_status(inner, EngineState::Ready, "Motor MLX listo");
                return Err(format!("El motor devolvió un audio inválido: {err}"));
            }
        };
    set_status(inner, EngineState::Ready, "Motor MLX listo");
    Ok((bytes, normalized.duration, normalized.sample_rate))
}

pub async fn synthesize(
    app: &AppHandle,
    inner: &EngineInner,
    request: SynthRequest,
    meta: Option<SynthMeta>,
) -> Result<SynthResult, String> {
    let port = ensure_ready(app, inner).await?;

    set_status(inner, EngineState::Generating, "Sintetizando audio…");
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            set_status(inner, EngineState::Ready, "Motor MLX listo");
            return Err(format!("No pude crear el cliente HTTP: {err}"));
        }
    };

    let started = std::time::Instant::now();
    let response = client
        .post(format!("http://127.0.0.1:{port}/generate"))
        .json(&request)
        .send()
        .await;

    match response {
        Ok(response) if response.status().is_success() => {
            match response.json::<SynthResult>().await {
                Ok(result) => {
                    let elapsed = started.elapsed().as_secs_f64();
                    let _ = crate::eta::record(app, elapsed, result.duration as f64);
                    if let Some(meta) = meta.as_ref() {
                        if let Err(err) = crate::history::save(app, &request, Some(meta), &result) {
                            log::warn!("No pude guardar el audio en el historial: {err}");
                        }
                    }
                    set_status(inner, EngineState::Ready, "Motor MLX listo");
                    Ok(result)
                }
                Err(err) => {
                    set_status(inner, EngineState::Ready, "Error de generación");
                    Err(format!("Respuesta inválida del motor: {err}"))
                }
            }
        }
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            set_status(inner, EngineState::Ready, "Error de generación");
            Err(format!("El motor devolvió HTTP {status}: {body}"))
        }
        Err(err) => {
            set_status(inner, EngineState::Ready, "Error de generación");
            Err(format!("No pude conectar con el motor: {err}"))
        }
    }
}

pub fn logs(app: &AppHandle) -> Result<String, String> {
    let path = log_path(app)?;
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(_) => return Ok(String::new()),
    };
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let start = len.saturating_sub(64 * 1024);
    file.seek(SeekFrom::Start(start))
        .map_err(|err| format!("No pude leer el log: {err}"))?;
    let mut output = String::new();
    file.read_to_string(&mut output)
        .map_err(|err| format!("No pude leer el log: {err}"))?;
    Ok(output)
}

#[allow(dead_code)]
pub fn engine_dir(app: &AppHandle) -> Option<PathBuf> {
    app_engine_dir(app).ok()
}

pub fn recover_pack(app: &AppHandle) -> Result<(), String> {
    let destination = app_engine_dir(app)?;
    let backup = destination.with_extension("backup");
    let temp = destination.with_extension("updating");
    if temp.exists() {
        let _ = fs::remove_dir_all(&temp);
    }
    if !destination.exists() && backup.exists() {
        fs::rename(&backup, &destination)
            .map_err(|err| format!("No pude recuperar el engine pack anterior: {err}"))?;
    } else if destination.exists() && backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}

pub fn pack_version(app: &AppHandle) -> Option<String> {
    let path = app_engine_dir(app).ok()?.join("VERSION");
    fs::read_to_string(path)
        .ok()
        .map(|version| version.trim().to_string())
        .filter(|version| !version.is_empty())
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

pub fn import_pack(app: &AppHandle, source: &Path) -> Result<PathBuf, String> {
    let python = source.join("bin").join("python");
    let server = source.join("server.py");
    if !python.is_file() || !server.is_file() {
        return Err("El engine pack debe contener bin/python y server.py en la raíz.".to_string());
    }
    let destination = app_engine_dir(app)?;
    if source.canonicalize().ok() == destination.canonicalize().ok() {
        return Err("El pack ya está instalado en esa ruta.".to_string());
    }
    let temp = destination.with_extension("updating");
    let backup = destination.with_extension("backup");
    let _ = fs::remove_dir_all(&temp);
    let _ = fs::remove_dir_all(&backup);
    if let Err(err) = copy_dir(source, &temp) {
        let _ = fs::remove_dir_all(&temp);
        return Err(err);
    }
    if destination.exists() {
        fs::rename(&destination, &backup)
            .map_err(|err| format!("No pude apartar el engine pack anterior: {err}"))?;
    }
    if let Err(err) = fs::rename(&temp, &destination) {
        let _ = fs::remove_dir_all(&temp);
        if backup.exists() {
            let _ = fs::rename(&backup, &destination);
        }
        return Err(format!("No pude activar el engine pack: {err}"));
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(destination)
}

#[allow(dead_code)]
fn server_exists(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_engine_pack_tree() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("lukuma-engine-{nanos}"));
        let source = base.join("source");
        let target = base.join("target");
        fs::create_dir_all(source.join("bin")).unwrap();
        fs::write(source.join("bin/python"), b"python").unwrap();
        fs::write(source.join("server.py"), b"server").unwrap();
        fs::write(source.join("VERSION"), b"0.1.0\n").unwrap();
        copy_dir(&source, &target).unwrap();
        assert_eq!(fs::read(target.join("bin/python")).unwrap(), b"python");
        assert_eq!(fs::read(target.join("VERSION")).unwrap(), b"0.1.0\n");
        fs::remove_dir_all(&base).unwrap();
    }
}
