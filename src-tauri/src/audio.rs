use std::fs;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use hound::{SampleFormat, WavReader};

pub struct MergedAudio {
    pub wav: Vec<u8>,
    pub duration: f32,
    pub sample_rate: u32,
}

pub struct PcmAudio {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u16,
}

pub struct MixSource {
    pub audio: PcmAudio,
    pub start: f64,
    pub source_in: f64,
    pub source_out: f64,
    pub gain: f32,
    pub fade_in: f32,
    pub fade_out: f32,
}

fn samples_to_i16<R: Read + Seek>(reader: &mut WavReader<R>) -> Result<Vec<i16>, String> {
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

pub fn read_wav(path: &Path) -> Result<PcmAudio, String> {
    let mut reader =
        WavReader::open(path).map_err(|err| format!("No pude leer {}: {err}", path.display()))?;
    let spec = reader.spec();
    if spec.sample_rate == 0 || spec.channels == 0 {
        return Err(format!("WAV inválido: {}", path.display()));
    }
    let samples = samples_to_i16(&mut reader)?;
    Ok(PcmAudio {
        samples,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
    })
}

fn source_sample(audio: &PcmAudio, frame: usize, channel: usize, out_channels: usize) -> f64 {
    let in_channels = audio.channels as usize;
    if in_channels == 0 {
        return 0.0;
    }
    if in_channels == 1 {
        return audio.samples.get(frame).copied().unwrap_or(0) as f64;
    }
    let base = frame.saturating_mul(in_channels);
    if out_channels == 1 {
        let total: i32 = (0..in_channels)
            .filter_map(|index| audio.samples.get(base + index))
            .map(|value| *value as i32)
            .sum();
        return total as f64 / in_channels as f64;
    }
    audio.samples.get(base + channel).copied().unwrap_or(0) as f64
}

pub fn mix_sources(
    sample_rate: u32,
    channels: u16,
    duration: f64,
    sources: &[MixSource],
) -> Result<Vec<i16>, String> {
    if sample_rate == 0 || channels == 0 {
        return Err("El proyecto tiene un formato de audio inválido.".to_string());
    }
    let frames = (duration.max(0.0) * sample_rate as f64).ceil() as usize;
    if frames == 0 {
        return Ok(Vec::new());
    }
    let mut mix = vec![0.0f64; frames * channels as usize];
    for source in sources {
        if source.audio.samples.is_empty() {
            continue;
        }
        let source_frames = source.audio.samples.len() / source.audio.channels as usize;
        let entry_duration = (source.source_out - source.source_in).max(0.0);
        if source_frames == 0 || entry_duration <= 0.0 {
            continue;
        }
        let out_start = (source.start * sample_rate as f64).round() as i64;
        let out_len = (entry_duration * sample_rate as f64).round() as usize;
        for frame in 0..out_len {
            let out_frame = out_start + frame as i64;
            if out_frame < 0 || out_frame >= frames as i64 {
                continue;
            }
            let time = frame as f64 / sample_rate as f64;
            let source_time =
                source.source_in + (time / entry_duration) * (source.source_out - source.source_in);
            let source_pos = source_time * source.audio.sample_rate as f64;
            if source_pos < 0.0 || source_pos >= source_frames as f64 {
                continue;
            }
            let source_frame = source_pos.floor() as usize;
            let mut envelope = source.gain.max(0.0) as f64;
            if source.fade_in > 0.0 && time < source.fade_in as f64 {
                envelope *= (time / source.fade_in as f64).clamp(0.0, 1.0);
            }
            let fade_out_start = entry_duration - source.fade_out.max(0.0) as f64;
            if source.fade_out > 0.0 && time > fade_out_start {
                envelope *= ((entry_duration - time) / source.fade_out as f64).clamp(0.0, 1.0);
            }
            let frame_base = out_frame as usize * channels as usize;
            for channel in 0..channels as usize {
                let sample = source_sample(&source.audio, source_frame, channel, channels as usize);
                mix[frame_base + channel] += sample * envelope;
            }
        }
    }
    Ok(mix
        .into_iter()
        .map(|value| value.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16)
        .collect())
}

pub fn wav_bytes(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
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
        "lukuma-audio".to_string()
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
        assert_eq!(safe_file_stem("   "), "lukuma-audio");
    }

    #[test]
    fn mixes_clips_at_offsets_with_fades() {
        let source = PcmAudio {
            samples: vec![1000; 500],
            sample_rate: 1000,
            channels: 1,
        };
        let sources = vec![MixSource {
            audio: source,
            start: 0.2,
            source_in: 0.0,
            source_out: 0.5,
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.1,
        }];
        let mix = mix_sources(1000, 1, 1.0, &sources).unwrap();
        assert_eq!(mix.len(), 1000);
        assert_eq!(mix[0], 0);
        assert_eq!(mix[200], 1000);
        assert_eq!(mix[599], 1000);
        assert!(mix[650] >= 400 && mix[650] <= 600);
        assert!(mix[699] > 0 && mix[699] < 100);
        assert_eq!(mix[700], 0);
    }

    #[test]
    fn duplicates_mono_into_stereo() {
        let source = PcmAudio {
            samples: vec![123, 456],
            sample_rate: 1000,
            channels: 1,
        };
        let sources = vec![MixSource {
            audio: source,
            start: 0.0,
            source_in: 0.0,
            source_out: 0.002,
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
        }];
        let mix = mix_sources(1000, 2, 0.002, &sources).unwrap();
        assert_eq!(mix, vec![123, 123, 456, 456]);
    }
}
