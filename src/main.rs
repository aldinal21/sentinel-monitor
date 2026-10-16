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
use std::env;
use std::thread::sleep;
use std::time::{Duration, Instant};

fn log(config: &Option<Config>, msg: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{}] {}", now, msg);
    println!("{}", line);

    if let Some(cfg) = config {
        let path = cfg.log_file();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path);
        if let Ok(ref mut file) = f {
            use std::io::Write;
            let _ = writeln!(file, "{}", line);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    let config = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[FATAL] Configuration error: {}", e);
            std::process::exit(1);
        }
    };

    let discord = DiscordClient::new(&config);

    // 1. Manual alert CLI mode: --alert --metric <m> --level <lvl> --value <val> [--message <msg>]
    if args.iter().any(|a| a == "--alert") {
        let mut metric = "manual";
        let mut level = "critical";
        let mut value = "N/A";
        let mut message = None;

        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--metric" if i + 1 < args.len() => {
                    metric = &args[i + 1];
                    i += 1;
                }
                "--level" if i + 1 < args.len() => {
                    level = &args[i + 1];
                    i += 1;
                }
                "--value" if i + 1 < args.len() => {
                    value = &args[i + 1];
                    i += 1;
                }
                "--message" if i + 1 < args.len() => {
                    message = Some(args[i + 1].as_str());
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }

        match discord.send_alert(metric, level, value, message, None) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("[ERROR] Failed to send alert: {}", e);
                std::process::exit(1);
            }
        }
    }

    let once = args.iter().any(|a| a == "--once");

    let cfg_opt = Some(config.clone());
    log(&cfg_opt, "Starting Sentinel Monitor Daemon (Rust)...");

    let mut collector = SystemCollector::new();
    let mut alert_checker = AlertChecker::new(&config);

    // Initial warm-up for CPU and network delta
    sleep(Duration::from_millis(500));

    let mut current_message_id = discord.load_status_message_id();
    let mut last_cronitor_ping = Instant::now() - Duration::from_secs(60);

    loop {
        let loop_start = Instant::now();

        // 1. Cloud heartbeat (Cronitor) every 60s
        if loop_start.duration_since(last_cronitor_ping) >= Duration::from_secs(60) {
            ping_cronitor(config.cronitor_ping_url.as_deref());
            last_cronitor_ping = loop_start;
        }

        // 2. Collect host metrics
        let metrics = collector.collect();

        // 3. Update Discord live status board
        match discord.update_status_board(&metrics, current_message_id.clone()) {
            Ok(new_id) => {
                current_message_id = Some(new_id);
            }
            Err(e) => {
                log(&cfg_opt, &format!("[Discord Error] {}", e));
            }
        }

        // 4. Incident alerting & threshold checks
        alert_checker.evaluate_and_notify(&discord, &metrics);

        if once {
            log(&cfg_opt, "Execution finished (--once).");
            break;
        }

        let elapsed = loop_start.elapsed();
        let sleep_duration = Duration::from_secs(30).saturating_sub(elapsed);
        sleep(sleep_duration);
    }
}
