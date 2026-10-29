use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub base_dir: PathBuf,
    pub discord_bot_token: String,
    pub status_channel_id: String,
    pub alert_channel_id: String,
    pub cronitor_ping_url: Option<String>,
    pub alert_cooldown_secs: u64,
    pub host_name: String,
    pub host_specs: String,
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let exe_path = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        let base_dir = if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
            PathBuf::from(manifest_dir)
        } else {
            exe_path
                .parent()
                .and_then(|p| {
                    if p.ends_with("target/debug") || p.ends_with("target/release") {
                        p.parent().and_then(|p2| p2.parent())
                    } else {
                        Some(p)
                    }
                })
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
        };

        let env_file = base_dir.join(".env");
        if env_file.exists() {
            let _ = dotenvy::from_path(&env_file);
        } else {
            let _ = dotenvy::dotenv();
        }

        let token = env::var("DISCORD_BOT_TOKEN")
            .map_err(|_| "Missing DISCORD_BOT_TOKEN in .env".to_string())?;

        let status_channel = env::var("DISCORD_STATUS_CHANNEL_ID")
            .or_else(|_| env::var("DISCORD_CHANNEL_ID"))
            .map_err(|_| "Missing DISCORD_STATUS_CHANNEL_ID or DISCORD_CHANNEL_ID in .env".to_string())?;

        let alert_channel = env::var("DISCORD_ALERT_CHANNEL_ID")
            .or_else(|_| env::var("DISCORD_CHANNEL_ID"))
            .unwrap_or_else(|_| status_channel.clone());

        let cronitor_ping_url = env::var("CRONITOR_PING_URL").ok().filter(|s| !s.trim().is_empty());

        let alert_cooldown_secs = env::var("ALERT_COOLDOWN_SECONDS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(900);

        let host_name = env::var("SENTINEL_HOST_NAME").unwrap_or_else(|_| {
            if cfg!(target_os = "windows") {
                "Win 11 Lite".to_string()
            } else {
                "Acer Debian 13".to_string()
            }
        });

        let host_specs = env::var("SENTINEL_HOST_SPECS").unwrap_or_else(|_| {
            if cfg!(target_os = "windows") {
                "Ryzen 7 8700G".to_string()
            } else {
                "Docker & Hermes Node".to_string()
            }
        });

        Ok(Self {
            base_dir,
            discord_bot_token: token.trim().to_string(),
            status_channel_id: status_channel.trim().to_string(),
            alert_channel_id: alert_channel.trim().to_string(),
            cronitor_ping_url: cronitor_ping_url.map(|s| s.trim().to_string()),
            alert_cooldown_secs,
            host_name,
            host_specs,
        })
    }

    pub fn status_file(&self) -> PathBuf {
        self.base_dir.join(".status_message_id.json")
    }

    pub fn alert_state_file(&self) -> PathBuf {
        self.base_dir.join(".alert_state.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.base_dir.join("sentinel.log")
    }
}
