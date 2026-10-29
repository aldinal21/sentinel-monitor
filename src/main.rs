#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod alert;
mod config;
mod cronitor;
mod discord;
mod metrics;

use alert::AlertChecker;
use config::Config;
use cronitor::ping_cronitor;
use discord::DiscordClient;
use metrics::SystemCollector;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn setup_logging(config: &Config) {
    let log_path = config.log_file();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .expect("Failed to open log file");

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let _ = writeln!(file, "[{}] === Sentinel Monitor Engine Starting ===", now);
}

fn log_msg(config: &Config, msg: &str) {
    let log_path = config.log_file();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{}] {}", now, msg);
    }
    println!("{}", msg);
}

fn main() {
    let config = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[FATAL] Configuration error: {}", e);
            std::process::exit(1);
        }
    };

    setup_logging(&config);
    log_msg(&config, &format!("Sentinel initialized for host: {} ({})", config.host_name, config.host_specs));

    let discord = DiscordClient::new(&config);
    let mut collector = SystemCollector::new();
    let mut alert_checker = AlertChecker::new(&config);

    // Initial warm-up for CPU metrics
    collector.collect();
    thread::sleep(Duration::from_millis(500));

    // Try reading existing message ID
    let mut current_msg_id: Option<String> = None;
    if config.status_file().exists() {
        if let Ok(content) = fs::read_to_string(config.status_file()) {
            let trimmed = content.trim().to_string();
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&trimmed) {
                if let Some(id) = val.get("message_id").and_then(|v| v.as_str()) {
                    current_msg_id = Some(id.to_string());
                } else if let Some(s) = val.as_str() {
                    current_msg_id = Some(s.to_string());
                }
            } else if !trimmed.is_empty() {
                current_msg_id = Some(trimmed);
            }
            if let Some(ref id) = current_msg_id {
                log_msg(&config, &format!("Found existing status message ID: {}", id));
            }
        }
    }

    let running = Arc::new(AtomicBool::new(true));

    log_msg(&config, "Starting main polling loop (30s interval)...");

    while running.load(Ordering::SeqCst) {
        let metrics = collector.collect();

        // 1. Update Discord Live Board
        match discord.update_status_board(&metrics, current_msg_id.clone()) {
            Ok(msg_id) => {
                if current_msg_id.as_deref() != Some(&msg_id) {
                    current_msg_id = Some(msg_id.clone());
                    let _ = fs::write(
                        config.status_file(),
                        serde_json::json!({ "message_id": &msg_id }).to_string(),
                    );
                    log_msg(&config, &format!("Status message ID created/updated: {}", msg_id));
                }
            }
            Err(e) => {
                log_msg(&config, &format!("[ERROR] Discord board update failed: {}", e));
            }
        }

        // 2. Alert Checks
        alert_checker.evaluate_and_notify(&discord, &metrics);

        // 3. Cronitor Snitch Ping
        ping_cronitor(config.cronitor_ping_url.as_deref());

        // Sleep 30s
        for _ in 0..30 {
            if !running.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    }

    log_msg(&config, "Sentinel Monitor stopped cleanly.");
}
