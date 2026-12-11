use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lukuma_core::SystemMetrics;
use sysinfo::System;

const GPU_CACHE: Duration = Duration::from_secs(2);

type GpuCache = Option<(Instant, Option<f32>, Option<u64>)>;

pub struct MonitorState {
    system: Mutex<Option<System>>,
    gpu: Mutex<GpuCache>,
}

impl MonitorState {
    pub fn new() -> Self {
        let system = System::new().ok().map(|mut system| {
            system.refresh_cpu_usage();
            system.refresh_memory();
            system
        });
        Self {
            system: Mutex::new(system),
            gpu: Mutex::new(None),
        }
    }
}

pub fn sample(state: &MonitorState) -> SystemMetrics {
    let (cpu_percent, ram_used_bytes, ram_total_bytes) = {
        let mut guard = state.system.lock().unwrap_or_else(|err| err.into_inner());
        let Some(system) = guard.as_mut() else {
            return SystemMetrics::default();
        };
        system.refresh_cpu_usage();
        system.refresh_memory();
        (
            system.global_cpu_usage(),
            system.used_memory(),
            system.total_memory(),
        )
    };
    let (gpu_percent, gpu_memory_bytes) = gpu_metrics(state);
    let ram_percent = if ram_total_bytes > 0 {
        (ram_used_bytes as f64 / ram_total_bytes as f64 * 100.0) as f32
    } else {
        0.0
    };
    SystemMetrics {
        cpu_percent: cpu_percent.clamp(0.0, 100.0),
        gpu_percent,
        gpu_memory_bytes,
        ram_used_bytes,
        ram_total_bytes,
        ram_percent,
        thermal_state: thermal_state().to_string(),
    }
}

fn gpu_metrics(state: &MonitorState) -> (Option<f32>, Option<u64>) {
    let now = Instant::now();
    let mut cache = state.gpu.lock().unwrap_or_else(|err| err.into_inner());
    if let Some((at, percent, memory)) = cache.as_ref() {
        if now.duration_since(*at) < GPU_CACHE {
            return (*percent, *memory);
        }
    }
    let (percent, memory) = read_ioreg();
    *cache = Some((now, percent, memory));
    (percent, memory)
}

fn read_ioreg() -> (Option<f32>, Option<u64>) {
    for class in ["AGXAccelerator", "IOAccelerator"] {
        let Ok(output) = Command::new("ioreg")
            .args(["-r", "-d", "1", "-c", class])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let percent = parse_number(&text, "\"Device Utilization %\"=").map(|value| value as f32);
        let memory = parse_number(&text, "\"In use system memory\"=").map(|value| value as u64);
        if percent.is_some() || memory.is_some() {
            return (percent, memory);
        }
    }
    (None, None)
}

fn parse_number(text: &str, marker: &str) -> Option<f64> {
    let rest = text.split(marker).nth(1)?;
    let number = rest
        .trim_start()
        .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .next()?;
    number.parse().ok()
}

#[cfg(target_os = "macos")]
fn thermal_state() -> &'static str {
    use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState};

    let state = NSProcessInfo::processInfo().thermalState();
    if state == NSProcessInfoThermalState::Critical {
        "Critical"
    } else if state == NSProcessInfoThermalState::Serious {
        "Serious"
    } else if state == NSProcessInfoThermalState::Fair {
        "Fair"
    } else {
        "Nominal"
    }
}

#[cfg(not(target_os = "macos"))]
fn thermal_state() -> &'static str {
    "Unknown"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ioreg_numbers() {
        let text = r#""PerformanceStatistics" = {"Device Utilization %"=42,"In use system memory"=409288704}"#;
        assert_eq!(parse_number(text, "\"Device Utilization %\"="), Some(42.0));
        assert_eq!(
            parse_number(text, "\"In use system memory\"="),
            Some(409288704.0)
        );
        assert_eq!(parse_number(text, "missing="), None);
    }

    #[test]
    fn samples_without_panicking() {
        let metrics = sample(&MonitorState::new());
        assert!(metrics.ram_total_bytes > 0);
        assert!(metrics.ram_percent >= 0.0);
        assert!(!metrics.thermal_state.is_empty());
    }
}
