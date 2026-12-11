use serde::{Deserialize, Serialize};

pub use lukuma_plfa::{Clip, Entry, Lane, PlfaProject, Severity, TrackType, ValidationIssue};

pub const TERMS_VERSION: &str = "2026-12-09";
pub const MODEL_ID: &str = "omnivoice-mlx";
pub const MODEL_NAME: &str = "OmniVoice";
pub const MODEL_REPO: &str = "mlx-community/OmniVoice-bf16";
pub const MODEL_LICENSE: &str = "CC-BY-NC";
pub const MODEL_APPROX_BYTES: u64 = 1_640_000_000;
pub const MODEL_FILES: [&str; 8] = [
    "config.json",
    "chat_template.jinja",
    "tokenizer.json",
    "tokenizer_config.json",
    "model.safetensors",
    "audio_tokenizer/config.json",
    "audio_tokenizer/preprocessor_config.json",
    "audio_tokenizer/model.safetensors",
];

pub const ASR_ID: &str = "qwen3-asr";
pub const ASR_NAME: &str = "Qwen3 ASR";
pub const ASR_REPO: &str = "mlx-community/Qwen3-ASR-0.6B-8bit";
pub const ASR_LICENSE: &str = "Apache-2.0";
pub const ASR_APPROX_BYTES: u64 = 1_010_000_000;
pub const ASR_FILES: [&str; 9] = [
    "chat_template.json",
    "config.json",
    "generation_config.json",
    "merges.txt",
    "model.safetensors",
    "model.safetensors.index.json",
    "preprocessor_config.json",
    "tokenizer_config.json",
    "vocab.json",
];

/// Estado del motor de inferencia tal como lo ve la UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineState {
    Stopped,
    Starting,
    Ready,
    Generating,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub state: EngineState,
    pub backend: String,
    pub device: String,
    pub message: String,
}

/// User preferences stored outside the onboarding/model state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    pub export_dir: Option<String>,
    pub theme: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            export_dir: None,
            theme: "dark".to_string(),
        }
    }
}

/// Live system metrics shown in the top bar and settings.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub gpu_percent: Option<f32>,
    pub gpu_memory_bytes: Option<u64>,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub ram_percent: f32,
    /// macOS thermal pressure: Nominal, Fair, Serious or Critical.
    pub thermal_state: String,
}

/// Measured synthesis speed used for ETA estimates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Calibration {
    /// Wall-clock seconds per second of generated audio.
    pub rtf: f64,
    /// Fixed engine overhead per request, in seconds.
    pub overhead: f64,
    pub samples: u32,
    pub updated: Option<String>,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            rtf: 1.0,
            overhead: 0.8,
            samples: 0,
            updated: None,
        }
    }
}

impl Calibration {
    /// Rough Spanish/English speech rate used to estimate audio duration from text.
    pub const CHARS_PER_SECOND: f64 = 14.0;

    pub fn estimate_seconds(&self, text: &str, steps: f64) -> Option<f64> {
        let chars = text.trim().chars().count() as f64;
        if chars == 0.0 {
            return None;
        }
        let audio_seconds = chars / Self::CHARS_PER_SECOND;
        let step_factor = (steps.clamp(4.0, 64.0) / 32.0).max(0.1);
        Some((self.overhead.max(0.0) + audio_seconds * self.rtf.max(0.05) * step_factor).max(0.3))
    }
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self::mock_ready()
    }
}

impl EngineStatus {
    pub fn mock_ready() -> Self {
        Self {
            state: EngineState::Ready,
            backend: "MLX".to_string(),
            device: "Apple Silicon".to_string(),
            message: "Motor listo (mock)".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthRequest {
    pub text: String,
    pub language: String,
    pub num_steps: u32,
    pub guidance_scale: f32,
    pub instruct: Option<String>,
    pub ref_audio: Option<String>,
    pub ref_text: Option<String>,
    pub duration_s: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthResult {
    pub audio_b64: String,
    pub sample_rate: u32,
    pub duration: f32,
    pub language: String,
    pub num_steps: u32,
}

/// Metadatos de presentación para guardar una síntesis en el historial.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SynthMeta {
    pub voice_name: Option<String>,
    pub voice_id: Option<String>,
    /// `create` o `design`.
    pub mode: Option<String>,
    /// Agrupa los segmentos generados en una misma toma.
    pub batch_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub created: String,
    #[serde(default)]
    pub created_label: String,
    pub title: String,
    pub text: String,
    pub voice_name: String,
    pub voice_id: Option<String>,
    pub language: String,
    pub duration: f32,
    pub num_steps: u32,
    pub guidance_scale: f32,
    pub mode: String,
    pub path: String,
    #[serde(default)]
    pub batch_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub path: String,
    pub name: String,
    pub duration: f32,
    pub sample_rate: u32,
    pub lanes: usize,
    pub clips: usize,
    pub updated: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectData {
    pub path: String,
    pub dir: String,
    pub name: String,
    pub project: PlfaProject,
    pub validation: Vec<ValidationIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VoiceKind {
    #[default]
    Cloned,
    Designed,
}

impl VoiceKind {
    pub fn label(self) -> &'static str {
        match self {
            VoiceKind::Cloned => "clonada",
            VoiceKind::Designed => "diseñada",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateVoiceRequest {
    pub audio_b64: String,
    pub filename: String,
    pub name: String,
    pub language: String,
    pub ref_text: String,
    pub consent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDesignedVoiceRequest {
    pub name: String,
    pub language: String,
    pub preset: String,
    pub instruct: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: String,
    #[serde(default)]
    pub kind: VoiceKind,
    pub name: String,
    pub language: String,
    pub ref_text: String,
    #[serde(default)]
    pub path: Option<String>,
    pub duration: f32,
    pub consent: bool,
    pub created: String,
    #[serde(default)]
    pub instruct: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
}

impl VoiceProfile {
    pub fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    }

    pub fn meta(&self) -> String {
        match self.kind {
            VoiceKind::Designed => format!(
                "{} · diseñada · {}",
                self.language,
                self.preset.as_deref().unwrap_or("sin preset")
            ),
            VoiceKind::Cloned => format!("{} · clonada · {:.0} s", self.language, self.duration),
        }
    }

    pub fn is_designed(&self) -> bool {
        self.kind == VoiceKind::Designed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelState {
    Missing,
    Cached,
    Installed,
    Downloading,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub license: String,
    pub size_bytes: u64,
    pub state: ModelState,
    pub path: Option<String>,
    pub error: Option<String>,
}

impl ModelStatus {
    pub fn is_ready(&self) -> bool {
        matches!(self.state, ModelState::Cached | ModelState::Installed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub terms_version: String,
    pub terms_accepted: bool,
    pub terms_accepted_at: Option<String>,
    pub onboarding_completed: bool,
    pub models_dir: String,
    pub hf_cache_dir: String,
    pub models: Vec<ModelStatus>,
}

impl AppState {
    fn mock_model(state: ModelState, path: Option<&str>) -> ModelStatus {
        ModelStatus {
            id: MODEL_ID.to_string(),
            name: MODEL_NAME.to_string(),
            description: "Clonación y diseño de voz · MLX bf16".to_string(),
            license: MODEL_LICENSE.to_string(),
            size_bytes: MODEL_APPROX_BYTES,
            state,
            path: path.map(str::to_string),
            error: None,
        }
    }

    fn mock_asr(state: ModelState, path: Option<&str>) -> ModelStatus {
        ModelStatus {
            id: ASR_ID.to_string(),
            name: ASR_NAME.to_string(),
            description: "Transcripción automática · MLX 8-bit".to_string(),
            license: ASR_LICENSE.to_string(),
            size_bytes: ASR_APPROX_BYTES,
            state,
            path: path.map(str::to_string),
            error: None,
        }
    }

    /// Estado de desarrollo para el navegador: onboarding pendiente.
    pub fn mock_onboarding() -> Self {
        Self {
            terms_version: String::new(),
            terms_accepted: false,
            terms_accepted_at: None,
            onboarding_completed: false,
            models_dir: "~/Library/Application Support/Lukuma/models".to_string(),
            hf_cache_dir: "~/.cache/huggingface/hub".to_string(),
            models: vec![
                Self::mock_model(ModelState::Cached, Some("Caché de HuggingFace (mock)")),
                Self::mock_asr(ModelState::Cached, Some("Caché de HuggingFace (mock)")),
            ],
        }
    }

    /// Estado de desarrollo para el navegador: app lista.
    pub fn mock_onboarded() -> Self {
        Self {
            terms_version: TERMS_VERSION.to_string(),
            terms_accepted: true,
            terms_accepted_at: Some("2026-12-09T00:00:00Z".to_string()),
            onboarding_completed: true,
            ..Self::mock_onboarding()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub active: bool,
    pub model_id: String,
    pub file: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub status: String,
    pub error: Option<String>,
}

impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            active: false,
            model_id: MODEL_ID.to_string(),
            file: String::new(),
            downloaded_bytes: 0,
            total_bytes: MODEL_APPROX_BYTES,
            percent: 0.0,
            status: "idle".to_string(),
            error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ready_states() {
        let cached = AppState::mock_onboarding();
        assert!(cached.models[0].is_ready());
        assert!(!cached.terms_accepted);
        assert!(!cached.onboarding_completed);
    }

    #[test]
    fn voice_profile_helpers() {
        let voice = VoiceProfile {
            id: "v1".to_string(),
            kind: VoiceKind::Cloned,
            name: "Paulina Ríos".to_string(),
            language: "es".to_string(),
            ref_text: "Hola".to_string(),
            path: Some("/tmp/ref.wav".to_string()),
            duration: 10.0,
            consent: true,
            created: "2026-12-10T00:00:00Z".to_string(),
            instruct: None,
            preset: None,
        };
        assert_eq!(voice.initials(), "PR");
        assert_eq!(voice.meta(), "es · clonada · 10 s");
        assert!(!voice.is_designed());

        let designed = VoiceProfile {
            kind: VoiceKind::Designed,
            path: None,
            duration: 0.0,
            consent: false,
            preset: Some("Mujer joven".to_string()),
            instruct: Some("female, young adult".to_string()),
            ..voice
        };
        assert!(designed.is_designed());
        assert_eq!(designed.meta(), "es · diseñada · Mujer joven");
    }

    #[test]
    fn app_state_serde_roundtrip() {
        let state = AppState::mock_onboarded();
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert!(back.terms_accepted);
        assert!(back.onboarding_completed);
        assert_eq!(back.models[0].id, MODEL_ID);
        assert_eq!(back.models[1].id, ASR_ID);
        assert_eq!(back.models[1].license, ASR_LICENSE);
    }

    #[test]
    fn calibration_estimates_scale_with_text_and_steps() {
        let calibration = Calibration::default();
        let base = calibration
            .estimate_seconds(&"a".repeat(140), 32.0)
            .unwrap();
        assert!((base - 10.8).abs() < 0.001);
        let high = calibration
            .estimate_seconds(&"a".repeat(140), 64.0)
            .unwrap();
        assert!((high - 20.8).abs() < 0.001);
        assert!(calibration.estimate_seconds("   ", 32.0).is_none());
        assert!(calibration.estimate_seconds("hola", 4.0).unwrap() >= 0.3);
    }

    #[test]
    fn calibration_defaults_and_serde_roundtrip() {
        let calibration = Calibration::default();
        assert_eq!(calibration.samples, 0);
        let json = serde_json::to_string(&calibration).unwrap();
        let back: Calibration = serde_json::from_str(&json).unwrap();
        assert!((back.rtf - 1.0).abs() < f64::EPSILON);
        assert!((back.overhead - 0.8).abs() < f64::EPSILON);
    }

    #[test]
    fn history_entries_tolerate_missing_local_label() {
        let raw = r#"{
            "id": "h1",
            "created": "2026-12-10T14:36:00Z",
            "title": "Hola",
            "text": "Hola",
            "voice_name": "Voz",
            "voice_id": null,
            "language": "es",
            "duration": 2.5,
            "num_steps": 32,
            "guidance_scale": 2.0,
            "mode": "create",
            "path": "/tmp/h1.wav"
        }"#;
        let entry: HistoryEntry = serde_json::from_str(raw).unwrap();
        assert!(entry.created_label.is_empty());
    }
}
