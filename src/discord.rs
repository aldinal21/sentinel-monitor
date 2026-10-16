use crate::config::Config;
use crate::metrics::{ProcMetric, SystemMetrics};
use chrono::Utc;
use serde_json::json;
use std::fs;

pub struct DiscordClient {
    client: reqwest::blocking::Client,
    token: String,
    status_channel_id: String,
    alert_channel_id: String,
    config: Config,
}

impl DiscordClient {
    pub fn new(config: &Config) -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent("SentinelMonitorRust/1.0")
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());

        Self {
            client,
            token: config.discord_bot_token.clone(),
            status_channel_id: config.status_channel_id.clone(),
            alert_channel_id: config.alert_channel_id.clone(),
            config: config.clone(),
        }
    }

    pub fn load_status_message_id(&self) -> Option<String> {
        let path = self.config.status_file();
        if path.exists() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(id) = val.get("message_id").and_then(|v| v.as_str()) {
                        let trimmed = id.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                    }
                }
            }
        }
        None
    }

    pub fn save_status_message_id(&self, id: &str) {
        let path = self.config.status_file();
        let data = json!({ "message_id": id });
        let _ = fs::write(path, data.to_string());
    }

    pub fn build_status_embed(&self, metrics: &SystemMetrics) -> serde_json::Value {
        let mem_p = metrics.mem_percent;
        let cpu_p = metrics.cpu_percent;

        let (status_badge, color) = if mem_p > 90.0 || cpu_p > 90.0 {
            ("🔴 CRITICAL", 0xED4245)
        } else if mem_p > 80.0 || cpu_p > 80.0 {
            ("🟡 ELEVATED", 0xFEE75C)
        } else {
            ("🟢 ONLINE", 0x57F287)
        };

        let now_ts = Utc::now().timestamp();
        let last_update_str = format!("<t:{}:R>", now_ts);

        // Disks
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

        // WSLC
        let wslc_text = if metrics.wslc_active {
            let container_list = if metrics.wslc_containers.is_empty() {
                "Active".to_string()
            } else {
                metrics.wslc_containers.join(", ")
            };
            format!("`{:.0} MB` RAM\nContainers: `{}`", metrics.wslc_mem_mb, container_list)
        } else {
            "Inactive / Idle".to_string()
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

        json!({
            "title": format!("🖥️ Host Status: {}", status_badge),
            "description": format!("**Pulse:** Updated {} • *If older than 1 min, host is OFFLINE/DOWN*", last_update_str),
            "color": color,
            "fields": [
                {
                    "name": "⚡ CPU & Temp",
                    "value": format!("Load: `{}%`\nTemp: `{}`\nUptime: `{}`", metrics.cpu_percent, metrics.temp, metrics.uptime),
                    "inline": true
                },
                {
                    "name": "🧠 RAM & Swap",
                    "value": format!("RAM: `{}/{} GB` ({}%)\nSwap: `{}%`", metrics.mem_used_gb, metrics.mem_total_gb, metrics.mem_percent, metrics.swap_percent),
                    "inline": true
                },
                {
                    "name": "🌐 Network I/O",
                    "value": net_text,
                    "inline": true
                },
                {
                    "name": "📦 wslc Containers",
                    "value": wslc_text,
                    "inline": true
                },
                {
                    "name": "🔥 Top RAM Consumers",
                    "value": proc_text,
                    "inline": true
                },
                {
                    "name": "🛡️ Host & Telemetry",
                    "value": "Host: `Win 11 Lite`\nAPU: `Ryzen 7 8700G`\nSnitch: `Cronitor 🟢`",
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
                self.status_channel_id, msg_id
            );

            let res = self
                .client
                .patch(&edit_url)
                .header("Authorization", &auth_val)
                .header("Content-Type", "application/json")
                .json(&payload)
                .send();

            match res {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        return Ok(msg_id);
                    } else if status == reqwest::StatusCode::NOT_FOUND {
                        eprintln!("[Discord] Status message {} not found (404), creating new one...", msg_id);
                    } else {
                        return Err(format!("Discord PATCH failed with HTTP {}", status));
                    }
                }
                Err(e) => {
                    return Err(format!("Discord PATCH request error: {}", e));
                }
            }
        }

        // Create new status message
        let post_url = format!(
            "https://discord.com/api/v10/channels/{}/messages",
            self.status_channel_id
        );

        let res = self
            .client
            .post(&post_url)
            .header("Authorization", &auth_val)
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .map_err(|e| format!("Discord POST error: {}", e))?;

        if !res.status().is_success() {
            return Err(format!("Discord POST failed with HTTP {}", res.status()));
        }

        let body: serde_json::Value = res
            .json()
            .map_err(|e| format!("Failed to parse Discord response JSON: {}", e))?;

        let new_id = body
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Response JSON missing id field".to_string())?
            .to_string();

        self.save_status_message_id(&new_id);
        println!("[Discord] Created new persistent status message ID: {}", new_id);
        Ok(new_id)
    }

    pub fn send_alert(
        &self,
        metric: &str,
        level: &str,
        value: &str,
        custom_msg: Option<&str>,
        top_procs: Option<&[ProcMetric]>,
    ) -> Result<(), String> {
        let color = if level.eq_ignore_ascii_case("critical") {
            0xED4245
        } else {
            0xFEE75C
        };

        let default_desc = format!(
            "Resource {} has reached {} threshold.",
            metric,
            level.to_uppercase()
        );
        let description = custom_msg.unwrap_or(&default_desc);

        let mut fields = vec![
            json!({ "name": "Metric", "value": metric, "inline": true }),
            json!({ "name": "Current Value", "value": value, "inline": true }),
            json!({ "name": "Severity", "value": level.to_uppercase(), "inline": true }),
        ];

        if let Some(procs) = top_procs {
            if !procs.is_empty() {
                let proc_lines: Vec<String> = procs
                    .iter()
                    .take(3)
                    .map(|p| format!("• `{}`: `{:.0} MB`", p.name, p.mem_mb))
                    .collect();
                fields.push(json!({
                    "name": "🔥 Top RAM Consumers",
                    "value": proc_lines.join("\n"),
                    "inline": false
                }));
            }
        }

        fields.push(json!({
            "name": "Host",
            "value": "Windows 11 (AMD Ryzen 7 8700G)",
            "inline": false
        }));

        let embed = json!({
            "title": format!("🚨 System Alert: {} ({})", metric.to_uppercase(), level.to_uppercase()),
            "description": description,
            "color": color,
            "fields": fields,
            "footer": { "text": "Sentinel Monitor Engine (Rust)" },
            "timestamp": Utc::now().to_rfc3339()
        });

        let payload = json!({ "embeds": [embed] });
        let auth_val = format!("Bot {}", self.token);
        let url = format!(
            "https://discord.com/api/v10/channels/{}/messages",
            self.alert_channel_id
        );

        let res = self
            .client
            .post(&url)
            .header("Authorization", &auth_val)
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .map_err(|e| format!("Discord alert POST error: {}", e))?;

        if res.status().is_success() {
            println!("[Discord] Alert sent: {} = {} ({})", metric, value, level);
            Ok(())
        } else {
            Err(format!("Discord alert POST failed: HTTP {}", res.status()))
        }
    }
}
