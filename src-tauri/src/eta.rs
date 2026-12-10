use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use lukuma_core::{Calibration, SynthRequest};
use tauri::AppHandle;

use crate::engine;
use crate::settings;

const FILE: &str = "calibration.json";

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings::app_data_dir(app)?.join(FILE))
}

pub fn load(app: &AppHandle) -> Calibration {
    let Ok(path) = path(app) else {
        return Calibration::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, calibration: &Calibration) -> Result<(), String> {
    let path = path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("No pude crear {}: {err}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(calibration)
        .map_err(|err| format!("No pude serializar la calibración: {err}"))?;
    fs::write(&tmp, raw).map_err(|err| format!("No pude escribir la calibración: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("No pude guardar la calibración: {err}"))?;
    Ok(())
}

pub(crate) fn apply_sample(
    mut calibration: Calibration,
    elapsed_seconds: f64,
    audio_seconds: f64,
) -> Calibration {
    if !elapsed_seconds.is_finite()
        || !audio_seconds.is_finite()
        || elapsed_seconds <= 0.0
        || audio_seconds <= 0.05
    {
        return calibration;
    }
    let sample =
        ((elapsed_seconds - calibration.overhead).max(0.0) / audio_seconds).clamp(0.1, 8.0);
    calibration.rtf = if calibration.samples == 0 {
        sample
    } else {
        calibration.rtf * 0.75 + sample * 0.25
    };
    calibration.samples = calibration.samples.saturating_add(1);
    calibration.updated = Some(Utc::now().to_rfc3339());
    calibration
}

pub fn record(app: &AppHandle, elapsed_seconds: f64, audio_seconds: f64) -> Calibration {
    let calibration = apply_sample(load(app), elapsed_seconds, audio_seconds);
    if let Err(err) = save(app, &calibration) {
        log::warn!("No pude guardar la calibración ETA: {err}");
    }
    calibration
}

pub async fn calibrate(
    app: &AppHandle,
    engine_inner: &engine::EngineInner,
) -> Result<Calibration, String> {
    let request = SynthRequest {
        text:
            "Esta es una prueba breve para calibrar el tiempo de generación de voz del motor local."
                .to_string(),
        language: "es".to_string(),
        num_steps: 32,
        guidance_scale: 2.0,
        instruct: None,
        ref_audio: None,
        ref_text: None,
        duration_s: None,
    };
    // synthesize records the measured RTF automatically; the audio is discarded.
    engine::synthesize(app, engine_inner, request, None).await?;
    Ok(load(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_running_average() {
        let mut calibration = Calibration::default();
        calibration = apply_sample(calibration, 4.8, 4.0);
        assert_eq!(calibration.samples, 1);
        assert!((calibration.rtf - 1.0).abs() < 0.001);

        calibration = apply_sample(calibration, 10.0, 4.0);
        assert_eq!(calibration.samples, 2);
        assert!((calibration.rtf - 1.325).abs() < 0.001);
        assert!(calibration.updated.is_some());
    }

    #[test]
    fn ignores_invalid_samples() {
        let calibration = Calibration::default();
        let unchanged = apply_sample(calibration.clone(), 0.0, 2.0);
        assert_eq!(unchanged.samples, 0);
        let unchanged = apply_sample(calibration, 2.0, 0.0);
        assert_eq!(unchanged.samples, 0);
    }
}
