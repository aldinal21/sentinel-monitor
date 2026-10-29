use crate::config::Config;
use crate::metrics::{ProcMetric, SystemMetrics};
use chrono::Utc;
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::time::Duration;

pub struct DiscordClient {
    client: Client,
    token: String,
    status_channel: String,
    alert_channel: String,
    config: Config,
}

impl DiscordClient {
    pub fn new(config: &Config) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to build reqwest HTTP client");

        Self {
            client,
            token: config.discord_bot_token.clone(),
            status_channel: config.status_channel_id.clone(),
            alert_channel: config.alert_channel_id.clone(),
            config: config.clone(),
        }
    }

    pub fn build_status_embed(&self, metrics: &SystemMetrics) -> Value {
        // Status Badge & Color
        let is_critical = metrics.cpu_percent >= 90.0
            || metrics.mem_percent >= 90.0
            || metrics.disks.iter().any(|d| {
                if cfg!(target_os = "windows") {
                    (d.mount.starts_with('C') || d.mount.starts_with('c')) && d.percent >= 90.0
                } else {
                    d.mount == "/" && d.percent >= 90.0
                }
            });

        let is_warning = metrics.cpu_percent >= 75.0
            || metrics.mem_percent >= 80.0
            || metrics.disks.iter().any(|d| {
                if cfg!(target_os = "windows") {
                    (d.mount.starts_with('C') || d.mount.starts_with('c')) && d.percent >= 80.0
                } else {
                    d.mount == "/" && d.percent >= 80.0
                }
            });

        let (status_badge, color) = if is_critical {
            ("🔴 CRITICAL", 0xED4245)
        } else if is_warning {
            ("🟡 WARNING", 0xFEE75C)
        } else {
            ("🟢 HEALTHY", 0x57F287)
        };

        // Format Disks
        let disk_lines: Vec<String> = metrics
            .disks
            .iter()
            .map(|d| {
                let warn = if d.percent > 85.0 { "⚠️ " } else { "" };
                let disk_label = if d.mount.starts_with('C') || d.mount.starts_with('c') {
                    "C: (KHALID NVMe)"
                } else if d.mount.starts_with('D') || d.mount.starts_with('d') {
                    "D: (SALADIN Scratch)"
                } else if d.mount.starts_with('Z') || d.mount.starts_with('z') {
                    "Z: (ZULFIQAR Storage)"
                } else if d.mount == "/" {
                    "/ (System Root)"
                } else {
                    &d.mount
                };
                format!(
                    "{}**{}**: `{}/{} GB` ({}%) • Free: `{} GB`",
                    warn, disk_label, d.used_gb, d.total_gb, d.percent, d.free_gb
                )
            })
            .collect();
        let disk_text = if disk_lines.is_empty() {
            "None detected".to_string()
        } else {
            disk_lines.join("\n")
        };

        // Top Procs
        let proc_lines: Vec<String> = metrics
            .top_procs
            .iter()
            .map(|p| format!("• `{}`: `{:.0} MB`", p.name, p.mem_mb))
            .collect();
        let proc_text = if proc_lines.is_empty() {
            "None".to_string()
        } else {
            proc_lines.join("\n")
        };

        let net_text = format!("⬇️ `{:.1} KB/s`\n⬆️ `{:.1} KB/s`", metrics.down_kb, metrics.up_kb);
        let last_update_str = format!("<t:{}:R>", Utc::now().timestamp());

        json!({
            "title": format!("🖥️ {} Status: {}", self.config.host_name, status_badge),
            "description": format!("**Pulse:** Updated {} • *If older than 1 min, host is OFFLINE/DOWN*", last_update_str),
            "color": color,
            "fields": [
                {
                    "name": "⚡ CPU & Temp",
                    "value": format!("Load: `{}%`\nTemp: `{}`\nUptime: `{}`", metrics.cpu_percent, metrics.temp, metrics.uptime),
                    "inline": true
                },
                {
                    "name": "📊 RAM & Swap",
                    "value": format!("RAM: `{}/{} GB` ({}%)\nSwap: `{}%`", metrics.mem_used_gb, metrics.mem_total_gb, metrics.mem_percent, metrics.swap_percent),
                    "inline": true
                },
                {
                    "name": "📶 Network I/O",
                    "value": net_text,
                    "inline": true
                },
                {
                    "name": "🔥 Top RAM Consumers",
                    "value": proc_text,
                    "inline": true
                },
                {
                    "name": "🛡️ Host & Telemetry",
                    "value": format!("Host: `{}`\nSpecs: `{}`\nSnitch: `Cronitor 🛰️`", self.config.host_name, self.config.host_specs),
                    "inline": true
                },
                {
                    "name": "💾 Physical Storage",
                    "value": disk_text,
                    "inline": false
                }
            ],
            "footer": {
                "text": "Auto-refreshes every 30s • Sentinel Monitor Engine (Rust)"
            },
            "timestamp": Utc::now().to_rfc3339()
        })
    }

    pub fn update_status_board(
        &self,
        metrics: &SystemMetrics,
        current_message_id: Option<String>,
    ) -> Result<String, String> {
        let embed = self.build_status_embed(metrics);
        let payload = json!({ "embeds": [embed] });

        let auth_val = format!("Bot {}", self.token);

        // If message_id exists, attempt PATCH
        if let Some(msg_id) = current_message_id {
            let edit_url = format!(
                "https://discord.com/api/v10/channels/{}/messages/{}",
                self.status_channel, msg_id
            );

            let res = self
                .client
                .patch(&edit_url)
                .header("Authorization", &auth_val)
                .header("Content-Type", "application/json")
                .json(&payload)
                .send();

            match res {
                Ok(response) => {
                    let status = response.status();
                    if status.is_success() {
                        return Ok(msg_id);
                    }
                    if status.as_u16() == 404 {
                        eprintln!("[WARN] Existing status message {} not found (deleted?). Creating a new one...", msg_id);
                    } else {
                        return Err(format!("PATCH failed with HTTP status {}", status));
                    }
                }
                Err(e) => {
                    return Err(format!("Network error while editing status message: {}", e));
                }
            }
        }

        // If no message_id or PATCH returned 404, POST new message
        let post_url = format!(
            "https://discord.com/api/v10/channels/{}/messages",
            self.status_channel
        );

        let res = self
            .client
            .post(&post_url)
            .header("Authorization", &auth_val)
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .map_err(|e| format!("Network error while creating status message: {}", e))?;

        if !res.status().is_success() {
            let body = res.text().unwrap_or_default();
            return Err(format!("POST status message failed: {}", body));
        }

        let body: Value = res
            .json()
            .map_err(|e| format!("Failed to parse Discord response JSON: {}", e))?;

        let new_id = body
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Response did not contain message id".to_string())?
            .to_string();

        Ok(new_id)
    }

    pub fn send_alert(
        &self,
        metric: &str,
        severity: &str,
        value: &str,
        custom_message: Option<&str>,
        top_procs: Option<&[ProcMetric]>,
    ) -> Result<(), String> {
        let color = if severity.eq_ignore_ascii_case("critical") {
            0xED4245
        } else {
            0xFEE75C
        };

        let title = format!("🚨 Alert: {} Threshold Exceeded ({})", metric.to_uppercase(), severity.to_uppercase());
        let desc = custom_message.unwrap_or("System metric has breached configured alert threshold.");

        let mut fields = vec![
            json!({
                "name": "Metric Value",
                "value": format!("`{}`", value),
                "inline": true
            }),
            json!({
                "name": "Host",
                "value": format!("{} ({})", self.config.host_name, self.config.host_specs),
                "inline": false
            }),
        ];

        if let Some(procs) = top_procs {
            let proc_lines: Vec<String> = procs
                .iter()
                .map(|p| format!("• `{}`: `{:.0} MB`", p.name, p.mem_mb))
                .collect();
            if !proc_lines.is_empty() {
                fields.push(json!({
                    "name": "Top RAM Consumers",
                    "value": proc_lines.join("\n"),
                    "inline": false
                }));
            }
        }

        let payload = json!({
            "content": "@everyone System Alert Triggered",
            "embeds": [{
                "title": title,
                "description": desc,
                "color": color,
                "fields": fields,
                "footer": {
                    "text": "Sentinel Monitor Engine (Rust) • Alert Dispatcher"
                },
                "timestamp": Utc::now().to_rfc3339()
            }]
        });

        let post_url = format!(
            "https://discord.com/api/v10/channels/{}/messages",
            self.alert_channel
        );

        let res = self
            .client
            .post(&post_url)
            .header("Authorization", format!("Bot {}", self.token))
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .map_err(|e| format!("Failed to send alert request: {}", e))?;

        let status = res.status();
        if !status.is_success() {
            let body = res.text().unwrap_or_default();
            return Err(format!("Alert delivery failed (HTTP {}): {}", status, body));
        }

        Ok(())
    }
}
