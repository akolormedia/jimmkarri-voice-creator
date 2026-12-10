//! PLF-A 1.0 — audio timeline format parser, writer and validator.
//!
//! The format is a flat, AI-friendly text format. This crate is intentionally
//! dependency-light and keeps unknown fields so external AI edits survive a
//! round-trip.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const MARKER: &str = "PLF-A1.0";
pub const DEFAULT_SAMPLE_RATE: u32 = 24_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlfaError {
    pub message: String,
}

impl PlfaError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PlfaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlfaError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum TrackType {
    Vox,
    Dlg,
    Mus,
    Amb,
    Sfx,
    Aud,
    Tag,
    Usr,
}

impl TrackType {
    pub fn code(self) -> &'static str {
        match self {
            TrackType::Vox => "VOX",
            TrackType::Dlg => "DLG",
            TrackType::Mus => "MUS",
            TrackType::Amb => "AMB",
            TrackType::Sfx => "SFX",
            TrackType::Aud => "AUD",
            TrackType::Tag => "TAG",
            TrackType::Usr => "USR",
        }
    }

    pub fn parse(value: &str) -> Result<Self, PlfaError> {
        match value {
            "VOX" => Ok(TrackType::Vox),
            "DLG" => Ok(TrackType::Dlg),
            "MUS" => Ok(TrackType::Mus),
            "AMB" => Ok(TrackType::Amb),
            "SFX" => Ok(TrackType::Sfx),
            "AUD" => Ok(TrackType::Aud),
            "TAG" => Ok(TrackType::Tag),
            "USR" => Ok(TrackType::Usr),
            other => Err(PlfaError::new(format!(
                "Tipo de track desconocido: {other}"
            ))),
        }
    }

    pub fn is_audio(self) -> bool {
        !matches!(self, TrackType::Tag | TrackType::Usr)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceKind {
    Cloned,
    Designed,
}

impl VoiceKind {
    pub fn parse(value: &str) -> Result<Self, PlfaError> {
        match value {
            "cloned" => Ok(VoiceKind::Cloned),
            "designed" => Ok(VoiceKind::Designed),
            other => Err(PlfaError::new(format!("Tipo de voz desconocido: {other}"))),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            VoiceKind::Cloned => "cloned",
            VoiceKind::Designed => "designed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawRef {
    pub clip_id: String,
    pub in_point: f64,
    pub out_point: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub kind: VoiceKind,
    pub vid: Option<String>,
    pub lang: Option<String>,
    pub desc: Option<String>,
    pub extra: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub id: String,
    pub name: String,
    pub gain: f32,
    pub mute: bool,
    pub extra: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub file: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub origin: Option<String>,
    pub voice: Option<String>,
    /// Optional provenance fields used by the app (allowed as PLF-A extensions).
    pub name: Option<String>,
    pub text: Option<String>,
    pub language: Option<String>,
    pub mode: Option<String>,
    pub steps: Option<u32>,
    pub guidance: Option<f32>,
    pub extra: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub in_point: f64,
    pub out_point: f64,
    pub track: TrackType,
    pub lane: Option<String>,
    pub raw: Option<RawRef>,
    pub gain: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub name: Option<String>,
    pub note: Option<String>,
    /// Type-specific and unknown fields, preserved in order.
    pub fields: Vec<(String, String)>,
}

impl Entry {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some((_, existing)) = self.fields.iter_mut().find(|(name, _)| name == key) {
            *existing = value;
        } else {
            self.fields.push((key.to_string(), value));
        }
    }

    pub fn duration(&self) -> f64 {
        self.out_point - self.in_point
    }
}

impl RawRef {
    pub fn parse(value: &str) -> Result<Self, PlfaError> {
        let (clip_id, range) = value
            .split_once('@')
            .ok_or_else(|| PlfaError::new(format!("raw inválido: {value}")))?;
        let (start, end) = range
            .split_once('-')
            .ok_or_else(|| PlfaError::new(format!("rango raw inválido: {value}")))?;
        Ok(Self {
            clip_id: clip_id.to_string(),
            in_point: parse_f64(start, "raw in")?,
            out_point: parse_f64(end, "raw out")?,
        })
    }

    pub fn render(&self) -> String {
        format!(
            "{}@{:.2}-{:.2}",
            self.clip_id, self.in_point, self.out_point
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlfaProject {
    pub project: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub context: String,
    pub app: Option<String>,
    pub app_version: Option<String>,
    pub reference: Option<String>,
    pub header_extra: Vec<(String, String)>,
    pub voices: Vec<Voice>,
    pub lanes: Vec<Lane>,
    pub clips: Vec<Clip>,
    pub entries: Vec<Entry>,
}

impl PlfaProject {
    pub fn new(project: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            project: project.into(),
            duration: 0.0,
            sample_rate: DEFAULT_SAMPLE_RATE,
            channels: 1,
            context: context.into(),
            app: Some("lukuma".to_string()),
            app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            reference: None,
            header_extra: Vec::new(),
            voices: Vec::new(),
            lanes: vec![Lane {
                id: "L1".to_string(),
                name: "Canal 1".to_string(),
                gain: 1.0,
                mute: false,
                extra: Vec::new(),
            }],
            clips: Vec::new(),
            entries: Vec::new(),
        }
    }

    pub fn parse(input: &str) -> Result<Self, PlfaError> {
        let mut lines = input.lines().enumerate();
        let (_, header_line) = lines
            .find(|(_, line)| !line.trim().is_empty())
            .ok_or_else(|| PlfaError::new("El archivo PLF-A está vacío."))?;
        let header = parse_header(header_line)?;

        let mut project = Self {
            project: header.project,
            duration: header.duration,
            sample_rate: header.sample_rate,
            channels: header.channels,
            context: header.context,
            app: header.app,
            app_version: header.app_version,
            reference: header.reference,
            header_extra: header.extra,
            voices: Vec::new(),
            lanes: Vec::new(),
            clips: Vec::new(),
            entries: Vec::new(),
        };

        enum Mode {
            Voices,
            Lanes,
            Clips,
            Timeline,
        }
        let mut mode = Mode::Voices;
        let mut seen_timeline = false;

        for (number, line) in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match trimmed {
                "VOICES:" => {
                    if seen_timeline {
                        return Err(PlfaError::new("VOICES: debe ir antes del timeline."));
                    }
                    mode = Mode::Voices;
                    continue;
                }
                "LANES:" => {
                    if seen_timeline {
                        return Err(PlfaError::new("LANES: debe ir antes del timeline."));
                    }
                    mode = Mode::Lanes;
                    continue;
                }
                "CLIPS:" => {
                    if seen_timeline {
                        return Err(PlfaError::new("CLIPS: debe ir antes del timeline."));
                    }
                    mode = Mode::Clips;
                    continue;
                }
                _ => {}
            }
            if trimmed.starts_with("i:") {
                seen_timeline = true;
                mode = Mode::Timeline;
            }
            let parsed = match mode {
                Mode::Voices => {
                    project.voices.push(parse_voice(trimmed, number + 1)?);
                    continue;
                }
                Mode::Lanes => {
                    project.lanes.push(parse_lane(trimmed, number + 1)?);
                    continue;
                }
                Mode::Clips => {
                    project.clips.push(parse_clip(trimmed, number + 1)?);
                    continue;
                }
                Mode::Timeline => parse_entry(trimmed, number + 1)?,
            };
            project.entries.push(parsed);
        }

        if project.lanes.is_empty() {
            return Err(PlfaError::new("El proyecto no tiene canales (LANES)."));
        }
        Ok(project)
    }

    pub fn to_plfa(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{MARKER} proj:{} dur:{:.2} sr:{} ch:{} ctx:{}",
            format_value(&self.project),
            self.duration.max(0.0),
            self.sample_rate,
            self.channels,
            quote(&self.context)
        ));
        if let Some(app) = &self.app {
            out.push_str(&format!(" app:{}", format_value(app)));
        }
        if let Some(version) = &self.app_version {
            out.push_str(&format!(" appv:{}", format_value(version)));
        }
        if let Some(reference) = &self.reference {
            out.push_str(&format!(" ref:{}", format_value(reference)));
        }
        for (key, value) in &self.header_extra {
            out.push_str(&format!(" {}:{}", key, format_value(value)));
        }
        out.push_str("\n\nVOICES:\n");
        for voice in &self.voices {
            out.push_str(&format!(
                "  {}  nombre:{}  kind:{}",
                voice.id,
                format_value(&voice.name),
                voice.kind.code()
            ));
            if let Some(vid) = &voice.vid {
                out.push_str(&format!("  vid:{}", format_value(vid)));
            }
            if let Some(lang) = &voice.lang {
                out.push_str(&format!("  lang:{}", format_value(lang)));
            }
            if let Some(desc) = &voice.desc {
                out.push_str(&format!("  desc:{}", format_value(desc)));
            }
            for (key, value) in &voice.extra {
                out.push_str(&format!("  {}:{}", key, format_value(value)));
            }
            out.push('\n');
        }
        out.push_str("\nLANES:\n");
        for lane in &self.lanes {
            out.push_str(&format!(
                "  {}  nombre:{}  gain:{:.2}  mute:{}",
                lane.id,
                format_value(&lane.name),
                lane.gain,
                if lane.mute { 1 } else { 0 }
            ));
            for (key, value) in &lane.extra {
                out.push_str(&format!("  {}:{}", key, format_value(value)));
            }
            out.push('\n');
        }
        out.push_str("\nCLIPS:\n");
        for clip in &self.clips {
            out.push_str(&format!(
                "  {}  file:{}  dur:{:.2}  sr:{}  ch:{}",
                clip.id,
                format_value(&clip.file),
                clip.duration,
                clip.sample_rate,
                clip.channels
            ));
            if let Some(origin) = &clip.origin {
                out.push_str(&format!("  origin:{}", format_value(origin)));
            }
            if let Some(voice) = &clip.voice {
                out.push_str(&format!("  voice:{}", format_value(voice)));
            }
            if let Some(name) = &clip.name {
                out.push_str(&format!("  name:{}", format_value(name)));
            }
            if let Some(text) = &clip.text {
                out.push_str(&format!("  text:{}", quote(text)));
            }
            if let Some(language) = &clip.language {
                out.push_str(&format!("  lang:{}", format_value(language)));
            }
            if let Some(mode) = &clip.mode {
                out.push_str(&format!("  mode:{}", format_value(mode)));
            }
            if let Some(steps) = clip.steps {
                out.push_str(&format!("  steps:{steps}"));
            }
            if let Some(guidance) = clip.guidance {
                out.push_str(&format!("  guidance:{guidance:.2}"));
            }
            for (key, value) in &clip.extra {
                out.push_str(&format!("  {}:{}", key, format_value(value)));
            }
            out.push('\n');
        }
        out.push('\n');

        let mut entries: Vec<&Entry> = self.entries.iter().collect();
        entries.sort_by(|a, b| {
            a.in_point
                .partial_cmp(&b.in_point)
                .unwrap_or(Ordering::Equal)
        });
        for entry in entries {
            out.push_str(&format!(
                "i:{:.2}  o:{:.2}  T:{}",
                entry.in_point,
                entry.out_point,
                entry.track.code()
            ));
            if let Some(lane) = &entry.lane {
                out.push_str(&format!("  lane:{}", format_value(lane)));
            }
            if let Some(raw) = &entry.raw {
                out.push_str(&format!("  raw:{}", raw.render()));
            }
            if (entry.gain - 1.0).abs() > f32::EPSILON {
                out.push_str(&format!("  gain:{:.2}", entry.gain));
            }
            if entry.fade_in > 0.0 {
                out.push_str(&format!("  fade_i:{:.2}", entry.fade_in));
            }
            if entry.fade_out > 0.0 {
                out.push_str(&format!("  fade_o:{:.2}", entry.fade_out));
            }
            if let Some(name) = &entry.name {
                out.push_str(&format!("  name:{}", format_value(name)));
            }
            if let Some(note) = &entry.note {
                out.push_str(&format!("  note:{}", format_value(note)));
            }
            for (key, value) in &entry.fields {
                if entry.track == TrackType::Usr && key == "text" {
                    out.push_str(&format!("  {}", quote(value)));
                } else {
                    out.push_str(&format!("  {}:{}", key, format_value(value)));
                }
            }
            out.push('\n');
        }
        out
    }

    pub fn recalculate_duration(&mut self) {
        let max = self
            .entries
            .iter()
            .filter(|entry| entry.track.is_audio())
            .map(|entry| entry.out_point)
            .fold(0.0f64, f64::max);
        self.duration = round2(max);
    }

    pub fn next_lane_id(&self) -> String {
        let next = self
            .lanes
            .iter()
            .filter_map(|lane| lane.id.strip_prefix('L'))
            .filter_map(|value| value.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        format!("L{next}")
    }

    pub fn next_voice_id(&self) -> String {
        let next = self
            .voices
            .iter()
            .filter_map(|voice| voice.id.strip_prefix('V'))
            .filter_map(|value| value.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        format!("V{next}")
    }

    pub fn next_clip_id(&self) -> String {
        let next = self
            .clips
            .iter()
            .filter_map(|clip| clip.id.strip_prefix("CLP"))
            .filter_map(|value| value.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        format!("CLP{next:03}")
    }

    pub fn lane_end(&self, lane_id: &str) -> f64 {
        self.entries
            .iter()
            .filter(|entry| entry.track.is_audio() && entry.lane.as_deref() == Some(lane_id))
            .map(|entry| entry.out_point)
            .fold(0.0f64, f64::max)
    }

    pub fn voice_by_vid(&self, vid: &str) -> Option<&Voice> {
        self.voices
            .iter()
            .find(|voice| voice.vid.as_deref() == Some(vid))
    }

    /// Move, trim or re-lane a timeline entry, optionally adjusting gain and fades.
    /// Timeline bounds and raw clip ranges stay in sync.
    #[allow(clippy::too_many_arguments)]
    pub fn update_entry(
        &mut self,
        index: usize,
        in_point: Option<f64>,
        out_point: Option<f64>,
        lane: Option<String>,
        gain: Option<f32>,
        fade_in: Option<f32>,
        fade_out: Option<f32>,
    ) -> Result<(), String> {
        let entry = self
            .entries
            .get(index)
            .cloned()
            .ok_or_else(|| "No encontré ese clip en el timeline.".to_string())?;
        let mut new_in = in_point.unwrap_or(entry.in_point);
        let mut new_out = out_point.unwrap_or(entry.out_point);
        if !new_in.is_finite() || !new_out.is_finite() {
            return Err("Los tiempos del clip no son válidos.".to_string());
        }
        if new_in < 0.0 || new_out - new_in < 0.05 {
            return Err("El clip debe durar al menos 0.05 s.".to_string());
        }

        let delta_in = new_in - entry.in_point;
        let delta_out = new_out - entry.out_point;
        let moved = (delta_in - delta_out).abs() < 0.011;
        let mut raw = entry.raw.clone();
        if let Some(raw_ref) = raw.as_mut() {
            if !moved {
                let clip = self
                    .clips
                    .iter()
                    .find(|clip| clip.id == raw_ref.clip_id)
                    .ok_or_else(|| "El clip de Media ya no existe.".to_string())?;
                let mut raw_in = raw_ref.in_point + delta_in;
                let mut raw_out = raw_ref.out_point + delta_out;
                if raw_in < 0.0 {
                    new_in -= raw_in;
                    raw_in = 0.0;
                }
                if raw_out > clip.duration {
                    new_out -= raw_out - clip.duration;
                    raw_out = clip.duration;
                }
                if new_out - new_in < 0.05 || raw_out - raw_in < 0.05 {
                    return Err("No hay material suficiente para ese recorte.".to_string());
                }
                raw_ref.in_point = round2(raw_in);
                raw_ref.out_point = round2(raw_out);
            }
        }

        let target_lane = lane.or_else(|| entry.lane.clone());
        if entry.track.is_audio() {
            let lane_id = target_lane
                .as_deref()
                .ok_or_else(|| "El clip no tiene canal.".to_string())?;
            if !self.lanes.iter().any(|lane| lane.id == lane_id) {
                return Err("No encontré ese canal.".to_string());
            }
            for (other_index, other) in self.entries.iter().enumerate() {
                if other_index == index
                    || !other.track.is_audio()
                    || other.lane.as_deref() != Some(lane_id)
                {
                    continue;
                }
                if new_in < other.out_point - 0.0001 && other.in_point < new_out - 0.0001 {
                    return Err(format!("El clip se solapa con otro en {lane_id}."));
                }
            }
        }

        let entry = &mut self.entries[index];
        entry.in_point = round2(new_in);
        entry.out_point = round2(new_out);
        entry.lane = target_lane;
        entry.raw = raw;
        if let Some(gain) = gain {
            entry.gain = gain.clamp(0.0, 2.0);
        }
        let duration = (entry.out_point - entry.in_point).max(0.0) as f32;
        let mut fade_in = fade_in.unwrap_or(entry.fade_in).max(0.0).min(duration);
        let mut fade_out = fade_out.unwrap_or(entry.fade_out).max(0.0).min(duration);
        if fade_in + fade_out > duration {
            let scale = duration / (fade_in + fade_out);
            fade_in *= scale;
            fade_out *= scale;
        }
        entry.fade_in = fade_in;
        entry.fade_out = fade_out;
        Ok(())
    }

    /// Split an audio entry at an absolute timeline position.
    pub fn split_entry(&mut self, index: usize, at: f64) -> Result<(), String> {
        let entry = self
            .entries
            .get(index)
            .cloned()
            .ok_or_else(|| "No encontré ese clip en el timeline.".to_string())?;
        if !entry.track.is_audio() {
            return Err("Solo se pueden dividir clips de audio.".to_string());
        }
        if !at.is_finite() || at <= entry.in_point + 0.05 || at >= entry.out_point - 0.05 {
            return Err("Mueve el cursor dentro del clip para dividirlo.".to_string());
        }
        let raw = entry
            .raw
            .as_ref()
            .ok_or_else(|| "El clip no tiene audio de origen.".to_string())?;
        let ratio = (at - entry.in_point) / (entry.out_point - entry.in_point);
        let raw_split = round2(raw.in_point + (raw.out_point - raw.in_point) * ratio);
        if raw_split <= raw.in_point + 0.001 || raw_split >= raw.out_point - 0.001 {
            return Err("El punto de división no es válido.".to_string());
        }

        let split_at = round2(at);
        let mut left = entry.clone();
        left.out_point = split_at;
        if let Some(raw) = left.raw.as_mut() {
            raw.out_point = raw_split;
        }
        left.fade_out = 0.0;
        left.fade_in = left
            .fade_in
            .min((left.out_point - left.in_point).max(0.0) as f32);

        let mut right = entry;
        right.in_point = split_at;
        if let Some(raw) = right.raw.as_mut() {
            raw.in_point = raw_split;
        }
        right.fade_in = 0.0;
        right.fade_out = right
            .fade_out
            .min((right.out_point - right.in_point).max(0.0) as f32);

        self.entries.splice(index..=index, [left, right]);
        Ok(())
    }

    pub fn remove_entry(&mut self, index: usize) -> Result<Entry, String> {
        if index >= self.entries.len() {
            return Err("No encontré ese clip en el timeline.".to_string());
        }
        Ok(self.entries.remove(index))
    }

    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let mut voice_ids = std::collections::HashSet::new();
        for voice in &self.voices {
            if !voice_ids.insert(voice.id.as_str()) {
                issues.push(issue(Error, format!("Voice ID duplicado: {}", voice.id)));
            }
        }
        let mut lane_ids = std::collections::HashSet::new();
        for lane in &self.lanes {
            if !lane_ids.insert(lane.id.as_str()) {
                issues.push(issue(Error, format!("Lane ID duplicado: {}", lane.id)));
            }
            if !(0.0..=2.0).contains(&lane.gain) {
                issues.push(issue(
                    Error,
                    format!("Gain fuera de rango en {}: {:.2}", lane.id, lane.gain),
                ));
            }
        }
        let mut clip_ids = std::collections::HashSet::new();
        for clip in &self.clips {
            if !clip_ids.insert(clip.id.as_str()) {
                issues.push(issue(Error, format!("Clip ID duplicado: {}", clip.id)));
            }
            if clip.file.contains("..") || clip.file.starts_with('/') {
                issues.push(issue(
                    Error,
                    format!("Ruta de clip inválida: {}", clip.file),
                ));
            }
            if let Some(voice) = &clip.voice {
                if !voice_ids.contains(voice.as_str()) {
                    issues.push(issue(
                        Error,
                        format!("Clip {} referencia una voz inexistente: {voice}", clip.id),
                    ));
                }
            }
        }

        let mut by_lane: std::collections::HashMap<&str, Vec<&Entry>> =
            std::collections::HashMap::new();
        for entry in &self.entries {
            if entry.in_point >= entry.out_point {
                issues.push(issue(
                    Error,
                    format!(
                        "i >= o en entrada T:{} ({:.2})",
                        entry.track.code(),
                        entry.in_point
                    ),
                ));
            }
            if !(0.0..=2.0).contains(&entry.gain) {
                issues.push(issue(
                    Error,
                    format!("Clip gain fuera de rango en i:{:.2}", entry.in_point),
                ));
            }
            if entry.fade_in < 0.0 || entry.fade_out < 0.0 {
                issues.push(issue(Error, "Fade negativo.".to_string()));
            }
            if entry.fade_in + entry.fade_out > entry.duration() as f32 + 0.0001 {
                issues.push(issue(
                    Error,
                    format!("Fades mayores que el clip en i:{:.2}", entry.in_point),
                ));
            }
            if entry.track.is_audio() {
                let Some(lane) = entry.lane.as_deref() else {
                    issues.push(issue(Error, "Entrada de audio sin lane.".to_string()));
                    continue;
                };
                if !lane_ids.contains(lane) {
                    issues.push(issue(Error, format!("Lane inexistente: {lane}")));
                }
                let Some(raw) = &entry.raw else {
                    issues.push(issue(Error, "Entrada de audio sin raw.".to_string()));
                    continue;
                };
                if !clip_ids.contains(raw.clip_id.as_str()) {
                    issues.push(issue(
                        Error,
                        format!("Raw referencia un clip inexistente: {}", raw.clip_id),
                    ));
                } else if let Some(clip) = self.clips.iter().find(|clip| clip.id == raw.clip_id) {
                    if raw.in_point < 0.0 || raw.out_point > clip.duration + 0.0001 {
                        issues.push(issue(
                            Error,
                            format!("Rango raw fuera del clip {}: {}", clip.id, raw.render()),
                        ));
                    }
                    if (raw.out_point - raw.in_point - entry.duration()).abs() > 0.011 {
                        issues.push(issue(
                            Error,
                            format!("Duración raw no coincide con i/o en {}", clip.id),
                        ));
                    }
                }
                by_lane.entry(lane).or_default().push(entry);
            }
            if entry.track == TrackType::Vox {
                match entry.get("spk") {
                    Some(spk) => {
                        if !voice_ids.contains(spk) {
                            issues.push(issue(
                                Error,
                                format!("VOX referencia voz inexistente: {spk}"),
                            ));
                        }
                    }
                    None => issues.push(issue(Error, "VOX sin spk.".to_string())),
                }
                if entry.get("text").is_none() {
                    issues.push(issue(Error, "VOX sin text.".to_string()));
                }
            }
            if entry.track == TrackType::Dlg {
                if let Some(spk) = entry.get("spk") {
                    if !voice_ids.contains(spk) {
                        issues.push(issue(
                            Error,
                            format!("DLG referencia voz inexistente: {spk}"),
                        ));
                    }
                }
            }
            if entry.track == TrackType::Tag && entry.get("lbl").is_none() {
                issues.push(issue(Error, "TAG sin lbl.".to_string()));
            }
            if entry.track == TrackType::Usr && entry.get("type").is_none() {
                issues.push(issue(Error, "USR sin type.".to_string()));
            }
        }
        for (lane, entries) in by_lane {
            let mut sorted = entries;
            sorted.sort_by(|a, b| {
                a.in_point
                    .partial_cmp(&b.in_point)
                    .unwrap_or(Ordering::Equal)
            });
            for pair in sorted.windows(2) {
                if pair[1].in_point < pair[0].out_point - 0.0001 {
                    issues.push(issue(
                        Error,
                        format!("Solapamiento en el canal {lane}: i:{:.2}", pair[1].in_point),
                    ));
                }
            }
        }
        self.recalculate_expected_duration(&mut issues);
        issues
    }

    fn recalculate_expected_duration(&self, issues: &mut Vec<ValidationIssue>) {
        let max = self
            .entries
            .iter()
            .filter(|entry| entry.track.is_audio())
            .map(|entry| entry.out_point)
            .fold(0.0f64, f64::max);
        if (round2(max) - self.duration).abs() > 0.011 {
            issues.push(issue(
                Warning,
                format!(
                    "Duración del header {:.2}, esperada {:.2}.",
                    self.duration, max
                ),
            ));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: Severity,
    pub message: String,
}

fn issue(severity: Severity, message: String) -> ValidationIssue {
    ValidationIssue { severity, message }
}

use Severity::{Error, Warning};

struct ParsedHeader {
    project: String,
    duration: f64,
    sample_rate: u32,
    channels: u16,
    context: String,
    app: Option<String>,
    app_version: Option<String>,
    reference: Option<String>,
    extra: Vec<(String, String)>,
}

fn parse_header(line: &str) -> Result<ParsedHeader, PlfaError> {
    let tokens = tokenize(line)?;
    if tokens.first().map(String::as_str) != Some(MARKER) {
        return Err(PlfaError::new(
            "El archivo no empieza con PLF-A1.0.".to_string(),
        ));
    }
    let mut fields = Vec::new();
    for token in tokens.into_iter().skip(1) {
        fields.push(split_field(&token)?);
    }
    let mut project = None;
    let mut duration = None;
    let mut sample_rate = None;
    let mut channels = None;
    let mut context = None;
    let mut app = None;
    let mut app_version = None;
    let mut reference = None;
    let mut extra = Vec::new();
    for (key, value) in fields {
        match key.as_str() {
            "proj" => project = Some(value),
            "dur" => duration = Some(parse_f64(&value, "dur")?),
            "sr" => sample_rate = Some(parse_u32(&value, "sr")?),
            "ch" => channels = Some(parse_u16(&value, "ch")?),
            "ctx" => context = Some(value),
            "app" => app = Some(value),
            "appv" => app_version = Some(value),
            "ref" => reference = Some(value),
            _ => extra.push((key, value)),
        }
    }
    Ok(ParsedHeader {
        project: project.ok_or_else(|| PlfaError::new("Falta proj:"))?,
        duration: duration.unwrap_or(0.0),
        sample_rate: sample_rate.ok_or_else(|| PlfaError::new("Falta sr:"))?,
        channels: channels.ok_or_else(|| PlfaError::new("Falta ch:"))?,
        context: context.ok_or_else(|| PlfaError::new("Falta ctx:"))?,
        app,
        app_version,
        reference,
        extra,
    })
}

fn parse_voice(line: &str, number: usize) -> Result<Voice, PlfaError> {
    let mut tokens = tokenize(line)?;
    if tokens.is_empty() {
        return Err(PlfaError::new(format!("Línea {number}: voz vacía.")));
    }
    let id = tokens.remove(0);
    if id.contains(':') {
        return Err(PlfaError::new(format!("Línea {number}: falta ID de voz.")));
    }
    let mut name = None;
    let mut kind = None;
    let mut vid = None;
    let mut lang = None;
    let mut desc = None;
    let mut extra = Vec::new();
    for token in tokens {
        let (key, value) = split_field(&token)?;
        match key.as_str() {
            "nombre" => name = Some(value),
            "kind" => kind = Some(VoiceKind::parse(&value)?),
            "vid" => vid = Some(value),
            "lang" => lang = Some(value),
            "desc" => desc = Some(value),
            _ => extra.push((key, value)),
        }
    }
    Ok(Voice {
        id,
        name: name.ok_or_else(|| PlfaError::new(format!("Línea {number}: voz sin nombre.")))?,
        kind: kind.ok_or_else(|| PlfaError::new(format!("Línea {number}: voz sin kind.")))?,
        vid,
        lang,
        desc,
        extra,
    })
}

fn parse_lane(line: &str, number: usize) -> Result<Lane, PlfaError> {
    let mut tokens = tokenize(line)?;
    if tokens.is_empty() {
        return Err(PlfaError::new(format!("Línea {number}: canal vacío.")));
    }
    let id = tokens.remove(0);
    if id.contains(':') {
        return Err(PlfaError::new(format!(
            "Línea {number}: falta ID de canal."
        )));
    }
    let mut name = None;
    let mut gain = 1.0f32;
    let mut mute = false;
    let mut extra = Vec::new();
    for token in tokens {
        let (key, value) = split_field(&token)?;
        match key.as_str() {
            "nombre" => name = Some(value),
            "gain" => gain = parse_f32(&value, "gain")?,
            "mute" => mute = value == "1" || value.eq_ignore_ascii_case("true"),
            _ => extra.push((key, value)),
        }
    }
    Ok(Lane {
        id,
        name: name.ok_or_else(|| PlfaError::new(format!("Línea {number}: canal sin nombre.")))?,
        gain,
        mute,
        extra,
    })
}

fn parse_clip(line: &str, number: usize) -> Result<Clip, PlfaError> {
    let mut tokens = tokenize(line)?;
    if tokens.is_empty() {
        return Err(PlfaError::new(format!("Línea {number}: clip vacío.")));
    }
    let id = tokens.remove(0);
    if id.contains(':') {
        return Err(PlfaError::new(format!("Línea {number}: falta ID de clip.")));
    }
    let mut file = None;
    let mut duration = None;
    let mut sample_rate = None;
    let mut channels = None;
    let mut origin = None;
    let mut voice = None;
    let mut name = None;
    let mut text = None;
    let mut language = None;
    let mut mode = None;
    let mut steps = None;
    let mut guidance = None;
    let mut extra = Vec::new();
    for token in tokens {
        let (key, value) = split_field(&token)?;
        match key.as_str() {
            "file" => file = Some(value),
            "dur" => duration = Some(parse_f64(&value, "dur")?),
            "sr" => sample_rate = Some(parse_u32(&value, "sr")?),
            "ch" => channels = Some(parse_u16(&value, "ch")?),
            "origin" => origin = Some(value),
            "voice" => voice = Some(value),
            "name" => name = Some(value),
            "text" => text = Some(value),
            "lang" => language = Some(value),
            "mode" => mode = Some(value),
            "steps" => steps = Some(parse_u32(&value, "steps")?),
            "guidance" => guidance = Some(parse_f32(&value, "guidance")?),
            _ => extra.push((key, value)),
        }
    }
    Ok(Clip {
        id,
        file: file.ok_or_else(|| PlfaError::new(format!("Línea {number}: clip sin file.")))?,
        duration: duration
            .ok_or_else(|| PlfaError::new(format!("Línea {number}: clip sin dur.")))?,
        sample_rate: sample_rate
            .ok_or_else(|| PlfaError::new(format!("Línea {number}: clip sin sr.")))?,
        channels: channels
            .ok_or_else(|| PlfaError::new(format!("Línea {number}: clip sin ch.")))?,
        origin,
        voice,
        name,
        text,
        language,
        mode,
        steps,
        guidance,
        extra,
    })
}

fn parse_entry(line: &str, number: usize) -> Result<Entry, PlfaError> {
    let tokens = tokenize(line)?;
    if tokens.len() < 3 {
        return Err(PlfaError::new(format!(
            "Línea {number}: entrada incompleta."
        )));
    }
    let (_, in_value) = split_field(&tokens[0])?;
    let (_, out_value) = split_field(&tokens[1])?;
    let (_, track_value) = split_field(&tokens[2])?;
    let in_point = parse_f64(&in_value, "i")?;
    let out_point = parse_f64(&out_value, "o")?;
    let track = TrackType::parse(&track_value)?;
    let mut entry = Entry {
        in_point,
        out_point,
        track,
        lane: None,
        raw: None,
        gain: 1.0,
        fade_in: 0.0,
        fade_out: 0.0,
        name: None,
        note: None,
        fields: Vec::new(),
    };
    for token in tokens.into_iter().skip(3) {
        if !token.contains(':') {
            entry.fields.push(("text".to_string(), token));
            continue;
        }
        let (key, value) = split_field(&token)?;
        match key.as_str() {
            "lane" => entry.lane = Some(value),
            "raw" => entry.raw = Some(RawRef::parse(&value)?),
            "gain" => entry.gain = parse_f32(&value, "gain")?,
            "fade_i" => entry.fade_in = parse_f64(&value, "fade_i")? as f32,
            "fade_o" => entry.fade_out = parse_f64(&value, "fade_o")? as f32,
            "name" => entry.name = Some(value),
            "note" => entry.note = Some(value),
            _ => entry.fields.push((key, value)),
        }
    }
    Ok(entry)
}

fn tokenize(line: &str) -> Result<Vec<String>, PlfaError> {
    let mut chars = line.chars().peekable();
    let mut tokens = Vec::new();
    loop {
        while chars.peek().is_some_and(|ch| ch.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut token = String::new();
        let mut quoted = false;
        while let Some(&ch) = chars.peek() {
            if ch == '"' {
                quoted = !quoted;
                chars.next();
                continue;
            }
            if ch == '\\' && quoted {
                chars.next();
                if let Some(next) = chars.next() {
                    token.push(next);
                }
                continue;
            }
            if ch.is_whitespace() && !quoted {
                break;
            }
            token.push(ch);
            chars.next();
        }
        if quoted {
            return Err(PlfaError::new("Comillas sin cerrar en la línea."));
        }
        tokens.push(token);
    }
    Ok(tokens)
}

fn split_field(token: &str) -> Result<(String, String), PlfaError> {
    let (key, value) = token
        .split_once(':')
        .ok_or_else(|| PlfaError::new(format!("Campo sin ':' — {token}")))?;
    if key.is_empty() {
        return Err(PlfaError::new("Campo con clave vacía."));
    }
    Ok((key.to_string(), value.to_string()))
}

fn parse_f64(value: &str, label: &str) -> Result<f64, PlfaError> {
    value
        .parse::<f64>()
        .map_err(|_| PlfaError::new(format!("{label} inválido: {value}")))
}

fn parse_f32(value: &str, label: &str) -> Result<f32, PlfaError> {
    value
        .parse::<f32>()
        .map_err(|_| PlfaError::new(format!("{label} inválido: {value}")))
}

fn parse_u32(value: &str, label: &str) -> Result<u32, PlfaError> {
    value
        .parse::<u32>()
        .map_err(|_| PlfaError::new(format!("{label} inválido: {value}")))
}

fn parse_u16(value: &str, label: &str) -> Result<u16, PlfaError> {
    value
        .parse::<u16>()
        .map_err(|_| PlfaError::new(format!("{label} inválido: {value}")))
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn format_value(value: &str) -> String {
    if value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch == '"' || ch == '\\')
    {
        quote(value)
    } else {
        value.to_string()
    }
}

fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"PLF-A1.0 proj:minimal dur:2.50 sr:24000 ch:1 ctx:"Minimal one-clip voice test." app:lukuma appv:0.1

VOICES:
  V1  nombre:Demo  kind:cloned  lang:es  desc:cloned-spanish-neutral

LANES:
  L1  nombre:Voz  gain:1.00  mute:0

CLIPS:
  CLP001  file:assets/demo.wav  dur:2.50  sr:24000  ch:1  origin:history

i:0.00  o:2.50  T:VOX  spk:V1  lane:L1  raw:CLP001@0.00-2.50  gain:1.00  fade_i:0.05  fade_o:0.05  text:"Hola."
"#;

    #[test]
    fn parses_minimal_example() {
        let project = PlfaProject::parse(MINIMAL).unwrap();
        assert_eq!(project.project, "minimal");
        assert_eq!(project.lanes.len(), 1);
        assert_eq!(project.clips.len(), 1);
        assert_eq!(project.entries.len(), 1);
        assert_eq!(project.entries[0].track, TrackType::Vox);
        assert_eq!(project.entries[0].get("text"), Some("Hola."));
        assert!(project
            .validate()
            .iter()
            .all(|issue| issue.severity != Severity::Error));
    }

    #[test]
    fn writes_sorted_roundtrip_with_unknown_fields() {
        let mut project = PlfaProject::parse(MINIMAL).unwrap();
        project.entries.push(Entry {
            in_point: 1.0,
            out_point: 2.0,
            track: TrackType::Usr,
            lane: None,
            raw: None,
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            name: None,
            note: None,
            fields: vec![
                ("type".to_string(), "note".to_string()),
                ("text".to_string(), "Editado por AI".to_string()),
                ("custom".to_string(), "keep-me".to_string()),
            ],
        });
        let text = project.to_plfa();
        let reparsed = PlfaProject::parse(&text).unwrap();
        assert_eq!(reparsed.entries.len(), 2);
        let usr = reparsed
            .entries
            .iter()
            .find(|entry| entry.track == TrackType::Usr)
            .unwrap();
        assert_eq!(usr.get("custom"), Some("keep-me"));
        assert_eq!(usr.get("text"), Some("Editado por AI"));
    }

    #[test]
    fn detects_overlap_and_bad_raw_range() {
        let text = MINIMAL.replace("i:0.00  o:2.50", "i:0.00  o:2.50\n#");
        let mut project = PlfaProject::parse(&text.replace("\n#", "")).unwrap();
        project.entries.push(Entry {
            in_point: 1.0,
            out_point: 2.0,
            track: TrackType::Aud,
            lane: Some("L1".to_string()),
            raw: Some(RawRef {
                clip_id: "CLP001".to_string(),
                in_point: 0.0,
                out_point: 99.0,
            }),
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            name: None,
            note: None,
            fields: Vec::new(),
        });
        let issues = project.validate();
        assert!(issues
            .iter()
            .any(|issue| issue.message.contains("Solapamiento")));
        assert!(issues
            .iter()
            .any(|issue| issue.message.contains("fuera del clip")));
        assert!(issues
            .iter()
            .any(|issue| issue.message.contains("no coincide")));
    }

    #[test]
    fn rejects_unknown_tracks() {
        let text = MINIMAL.replace("T:VOX", "T:WTF");
        assert!(PlfaProject::parse(&text).is_err());
    }

    #[test]
    fn generates_lane_and_clip_ids() {
        let project = PlfaProject::parse(MINIMAL).unwrap();
        assert_eq!(project.next_lane_id(), "L2");
        assert_eq!(project.next_clip_id(), "CLP002");
        assert_eq!(project.next_voice_id(), "V2");
        assert_eq!(project.lane_end("L1"), 2.5);
    }

    #[test]
    fn moves_and_trims_keeping_raw_in_sync() {
        let mut project = PlfaProject::parse(MINIMAL).unwrap();
        project
            .update_entry(0, Some(1.0), Some(3.5), None, None, None, None)
            .unwrap();
        assert_eq!(project.entries[0].in_point, 1.0);
        assert_eq!(project.entries[0].out_point, 3.5);
        let raw = project.entries[0].raw.as_ref().unwrap();
        assert_eq!((raw.in_point, raw.out_point), (0.0, 2.5));
        assert!(project
            .validate()
            .iter()
            .all(|issue| issue.severity != Severity::Error));

        project
            .update_entry(0, Some(1.5), Some(2.6), None, None, None, None)
            .unwrap();
        let raw = project.entries[0].raw.as_ref().unwrap();
        assert_eq!(raw.in_point, 0.5);
        assert_eq!(raw.out_point, 1.6);
        assert!(project
            .validate()
            .iter()
            .all(|issue| issue.severity != Severity::Error));
    }

    #[test]
    fn rejects_out_of_bounds_and_overlapping_entries() {
        let mut project = PlfaProject::parse(MINIMAL).unwrap();
        project
            .update_entry(0, Some(0.0), Some(99.0), None, None, None, None)
            .unwrap();
        assert_eq!(project.entries[0].out_point, 2.5);

        project
            .update_entry(0, Some(0.0), Some(1.0), None, None, None, None)
            .unwrap();
        project.entries.push(Entry {
            in_point: 2.0,
            out_point: 3.0,
            track: TrackType::Aud,
            lane: Some("L1".to_string()),
            raw: Some(RawRef {
                clip_id: "CLP001".to_string(),
                in_point: 0.0,
                out_point: 1.0,
            }),
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            name: None,
            note: None,
            fields: Vec::new(),
        });
        assert!(project
            .update_entry(1, Some(0.5), Some(1.5), None, None, None, None)
            .is_err());
    }

    #[test]
    fn splits_entry_and_distributes_fades() {
        let mut project = PlfaProject::parse(MINIMAL).unwrap();
        project.entries[0].fade_in = 0.2;
        project.entries[0].fade_out = 0.3;
        project.split_entry(0, 1.0).unwrap();
        assert_eq!(project.entries.len(), 2);
        assert_eq!(project.entries[0].in_point, 0.0);
        assert_eq!(project.entries[0].out_point, 1.0);
        assert_eq!(project.entries[0].fade_in, 0.2);
        assert_eq!(project.entries[0].fade_out, 0.0);
        assert_eq!(project.entries[1].in_point, 1.0);
        assert_eq!(project.entries[1].out_point, 2.5);
        assert_eq!(project.entries[1].fade_in, 0.0);
        assert_eq!(project.entries[1].fade_out, 0.3);
        let left_raw = project.entries[0].raw.as_ref().unwrap();
        let right_raw = project.entries[1].raw.as_ref().unwrap();
        assert_eq!(left_raw.out_point, 1.0);
        assert_eq!(right_raw.in_point, 1.0);
        assert!((right_raw.out_point - 2.5).abs() < 0.001);
        assert!(project
            .validate()
            .iter()
            .all(|issue| issue.severity != Severity::Error));
    }

    #[test]
    fn removes_entries() {
        let mut project = PlfaProject::parse(MINIMAL).unwrap();
        let removed = project.remove_entry(0).unwrap();
        assert_eq!(removed.track, TrackType::Vox);
        assert!(project.entries.is_empty());
        assert!(project.remove_entry(0).is_err());
    }
}
