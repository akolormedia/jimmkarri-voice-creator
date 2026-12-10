use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use base64::Engine as _;
use hound::{SampleFormat, WavReader};

pub struct MergedAudio {
    pub wav: Vec<u8>,
    pub duration: f32,
    pub sample_rate: u32,
}

fn samples_to_i16(reader: &mut WavReader<Cursor<Vec<u8>>>) -> Result<Vec<i16>, String> {
    let spec = reader.spec();
    match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("No pude leer muestras WAV: {err}")),
        (SampleFormat::Int, 24) => reader
            .samples::<i32>()
            .map(|sample| sample.map(|value| (value >> 8) as i16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("No pude leer muestras WAV: {err}")),
        (SampleFormat::Int, 32) => reader
            .samples::<i32>()
            .map(|sample| sample.map(|value| (value >> 16) as i16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("No pude leer muestras WAV: {err}")),
        (SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .map(|sample| sample.map(|value| (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("No pude leer muestras WAV: {err}")),
        _ => Err(format!(
            "Formato WAV no soportado: {:?} de {} bits.",
            spec.sample_format, spec.bits_per_sample
        )),
    }
}

pub fn merge_wavs(parts: &[String]) -> Result<MergedAudio, String> {
    if parts.is_empty() {
        return Err("No hay segmentos para unir.".to_string());
    }

    let mut samples: Vec<i16> = Vec::new();
    let mut sample_rate = 0u32;
    let mut channels = 0u16;

    for (index, encoded) in parts.iter().enumerate() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .map_err(|err| format!("Segmento {} inválido: {err}", index + 1))?;
        let mut reader = WavReader::new(Cursor::new(bytes))
            .map_err(|err| format!("No pude leer el segmento {}: {err}", index + 1))?;
        let spec = reader.spec();
        if index == 0 {
            sample_rate = spec.sample_rate;
            channels = spec.channels;
            if sample_rate == 0 || channels == 0 {
                return Err("El primer segmento tiene un WAV inválido.".to_string());
            }
        } else if spec.sample_rate != sample_rate || spec.channels != channels {
            return Err(
                "Los segmentos tienen distinta frecuencia o canales; no puedo unirlos.".to_string(),
            );
        }
        samples.extend(samples_to_i16(&mut reader)?);
    }

    let frames = samples.len() / channels as usize;
    let duration = frames as f32 / sample_rate as f32;
    Ok(MergedAudio {
        wav: wav_bytes(&samples, sample_rate, channels),
        duration,
        sample_rate,
    })
}

fn wav_bytes(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn safe_file_stem(title: &str) -> String {
    let line = title
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut stem: String = line
        .chars()
        .take(60)
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '-'
            } else {
                ch
            }
        })
        .collect();
    stem = stem
        .trim_matches(|ch: char| ch == '.' || ch.is_whitespace())
        .to_string();
    if stem.is_empty() {
        "jimmkarri-audio".to_string()
    } else {
        stem
    }
}

pub fn export_wav(audio_b64: &str, title: &str) -> Result<PathBuf, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(audio_b64.as_bytes())
        .map_err(|err| format!("Audio inválido para exportar: {err}"))?;
    let dir =
        dirs::download_dir().ok_or_else(|| "No encontré la carpeta de Descargas.".to_string())?;
    fs::create_dir_all(&dir).map_err(|err| format!("No pude crear {}: {err}", dir.display()))?;

    let stem = safe_file_stem(title);
    let mut path = dir.join(format!("{stem}.wav"));
    let mut suffix = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{suffix}.wav"));
        suffix += 1;
        if suffix > 999 {
            return Err("Hay demasiados archivos con ese nombre en Descargas.".to_string());
        }
    }
    fs::write(&path, bytes).map_err(|err| format!("No pude guardar el WAV: {err}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(samples: &[i16], rate: u32) -> String {
        base64::engine::general_purpose::STANDARD.encode(wav_bytes(samples, rate, 1))
    }

    #[test]
    fn merges_wav_segments_and_computes_duration() {
        let first = encode(&[100, 200, 300], 24_000);
        let second = encode(&[400, 500], 24_000);
        let merged = merge_wavs(&[first, second]).unwrap();
        assert_eq!(merged.sample_rate, 24_000);
        assert!((merged.duration - 5.0 / 24_000.0).abs() < 0.0001);

        let mut reader = WavReader::new(Cursor::new(merged.wav)).unwrap();
        let samples: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>().unwrap();
        assert_eq!(samples, vec![100, 200, 300, 400, 500]);
    }

    #[test]
    fn rejects_mismatched_rates() {
        let first = encode(&[1, 2], 24_000);
        let second = encode(&[3, 4], 48_000);
        assert!(merge_wavs(&[first, second]).is_err());
    }

    #[test]
    fn sanitizes_export_titles() {
        assert_eq!(safe_file_stem("Hola / mundo"), "Hola - mundo");
        assert_eq!(safe_file_stem("   "), "jimmkarri-audio");
    }
}
