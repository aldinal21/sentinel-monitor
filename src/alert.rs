use crate::config::Config;
use crate::discord::DiscordClient;
use crate::metrics::SystemMetrics;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct AlertState {
    pub last_sent: HashMap<String, u64>,
}

impl AlertState {
    pub fn load(config: &Config) -> Self {
        let path = config.alert_state_file();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(state) = serde_json::from_str::<HashMap<String, u64>>(&content) {
                    return Self { last_sent: state };
                }
            }
        }
        Self::default()
    }

    pub fn can_send(&self, metric: &str, cooldown_secs: u64) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        if let Some(&last) = self.last_sent.get(metric) {
            if now.saturating_sub(last) < cooldown_secs {
                return false;
            }
        }
        true
    }

    pub fn record_sent(&mut self, config: &Config, metric: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        self.last_sent.insert(metric.to_string(), now);
        let path = config.alert_state_file();
        if let Ok(content) = serde_json::to_string_pretty(&self.last_sent) {
            let _ = fs::write(path, content);
        }
    }
}

pub struct AlertChecker {
    config: Config,
    state: AlertState,
}

impl AlertChecker {
    pub fn new(config: &Config) -> Self {
        let state = AlertState::load(config);
        Self {
            config: config.clone(),
            state,
        }
    }

    pub fn evaluate_and_notify(&mut self, discord: &DiscordClient, metrics: &SystemMetrics) {
        let cooldown = self.config.alert_cooldown_secs;

        // 1. Check CPU
        if metrics.cpu_percent >= 90.0 {
            let metric_key = "cpu";
            if self.state.can_send(metric_key, cooldown) {
                let val_str = format!("{:.1}%", metrics.cpu_percent);
                let msg = format!("CPU usage is critically high: {}", val_str);
                if discord.send_alert(metric_key, "critical", &val_str, Some(&msg), Some(&metrics.top_procs)).is_ok() {
                    self.state.record_sent(&self.config, metric_key);
                }
            }
        }

        // 2. Check Memory
        if metrics.mem_percent >= 90.0 {
            let metric_key = "memory";
            if self.state.can_send(metric_key, cooldown) {
                let val_str = format!("{:.1}% ({:.1}/{} GB)", metrics.mem_percent, metrics.mem_used_gb, metrics.mem_total_gb);
                let msg = format!("Physical memory exhaustion risk: {}", val_str);
                if discord.send_alert(metric_key, "critical", &val_str, Some(&msg), Some(&metrics.top_procs)).is_ok() {
                    self.state.record_sent(&self.config, metric_key);
                }
            }
        }

        // 3. Check Disks (Primary storage: C: on Windows, / on Linux)
        for disk in &metrics.disks {
            let is_monitored = if cfg!(target_os = "windows") {
                disk.mount.starts_with('C') || disk.mount.starts_with('c')
            } else {
                disk.mount == "/"
            };

            if !is_monitored {
                continue;
            }

            let threshold = 90.0;

            if disk.percent >= threshold {
                let clean_key = disk.mount.to_lowercase().replace(':', "").replace('/', "root");
                let metric_key = format!("storage_{}", clean_key);
                if self.state.can_send(&metric_key, cooldown) {
                    let val_str = format!("{:.1}% ({:.1}/{} GB)", disk.percent, disk.used_gb, disk.total_gb);
                    let msg = format!("Root filesystem '{}' is critically low: Free {:.1} GB ({})", disk.mount, disk.free_gb, val_str);
                    if discord.send_alert(&metric_key, "critical", &val_str, Some(&msg), None).is_ok() {
                        self.state.record_sent(&self.config, &metric_key);
                    }
                }
            }
        }
    }
}
