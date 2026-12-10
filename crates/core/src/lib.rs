use serde::{Deserialize, Serialize};

/// Estado del motor de inferencia tal como lo ve la UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineState {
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
