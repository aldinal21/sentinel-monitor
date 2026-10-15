use std::time::Duration;

pub fn ping_cronitor(ping_url: Option<&str>) {
    let Some(url) = ping_url else { return };
    if url.trim().is_empty() {
        return;
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("SentinelHeartbeatRust/1.0")
        .build();

    if let Ok(c) = client {
        let _ = c.get(url).send();
    }
}
