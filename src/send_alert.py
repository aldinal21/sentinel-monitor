import sys
import os
import time
import json
import argparse
from pathlib import Path
from urllib import request, error

BASE_DIR = Path(__file__).resolve().parent.parent
ENV_FILE = BASE_DIR / ".env"
STATE_FILE = BASE_DIR / ".alert_state.json"
LOG_FILE = BASE_DIR / "alert.log"

def log(msg: str):
    timestamp = time.strftime("%Y-%m-%d %H:%M:%S")
    line = f"[{timestamp}] {msg}\n"
    try:
        with open(LOG_FILE, "a", encoding="utf-8") as f:
            f.write(line)
    except Exception:
        pass
    try:
        sys.stderr.write(line)
    except Exception:
        pass

def load_env() -> dict:
    env_vars = {}
    if not ENV_FILE.exists():
        return env_vars
    with open(ENV_FILE, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            if "=" in line:
                k, v = line.split("=", 1)
                env_vars[k.strip()] = v.strip()
    return env_vars

def check_cooldown(metric: str, cooldown_secs: int) -> bool:
    state = {}
    if STATE_FILE.exists():
        try:
            with open(STATE_FILE, "r", encoding="utf-8") as f:
                state = json.load(f)
        except Exception:
            state = {}

    now = time.time()
    last_sent = state.get(metric, 0)
    if now - last_sent < cooldown_secs:
        return False

    state[metric] = now
    try:
        with open(STATE_FILE, "w", encoding="utf-8") as f:
            json.dump(state, f, indent=2)
    except Exception as e:
        log(f"Warning: could not write state file: {e}")
    return True

def send_discord_message(token: str, channel_id: str, metric: str, level: str, value: str, msg: str):
    url = f"https://discord.com/api/v10/channels/{channel_id}/messages"
    color = 0xED4245 if level.lower() == "critical" else 0xFEE75C

    payload = {
        "embeds": [
            {
                "title": f"🚨 System Alert: {metric.upper()} ({level.upper()})",
                "description": msg or f"Resource {metric} has reached {level.upper()} threshold.",
                "color": color,
                "fields": [
                    {"name": "Metric", "value": metric, "inline": True},
                    {"name": "Current Value", "value": str(value), "inline": True},
                    {"name": "Severity", "value": level.upper(), "inline": True},
                    {"name": "Host", "value": "Windows 11 (AMD Ryzen 7 8700G)", "inline": False}
                ],
                "footer": {"text": "Sentinel Monitor Engine"},
                "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
            }
        ]
    }

    data = json.dumps(payload).encode("utf-8")
    req = request.Request(
        url,
        data=data,
        headers={
            "Authorization": f"Bot {token}",
            "Content-Type": "application/json",
            "User-Agent": "SentinelAlert/1.0"
        },
        method="POST"
    )

    try:
        with request.urlopen(req, timeout=10) as resp:
            log(f"Alert sent successfully for {metric} ({level}): HTTP {resp.status}")
    except error.HTTPError as e:
        resp_body = e.read().decode("utf-8", errors="replace")
        log(f"HTTP Error {e.code} sending alert for {metric}: {resp_body}")
    except Exception as e:
        log(f"Connection error sending alert for {metric}: {e}")

def main():
    parser = argparse.ArgumentParser(description="Send Sentinel alert to Discord")
    parser.add_argument("--metric", default="system", help="Metric name (cpu, mem, fs, etc)")
    parser.add_argument("--level", default="critical", help="Alert level (warning, critical)")
    parser.add_argument("--value", default="N/A", help="Metric value")
    parser.add_argument("--msg", default="", help="Optional description message")
    parser.add_argument("--force", action="store_true", help="Bypass cooldown check")
    args = parser.parse_args()

    env = load_env()
    token = env.get("DISCORD_BOT_TOKEN", "").strip()
    channel_id = env.get("DISCORD_ALERT_CHANNEL_ID", "").strip() or env.get("DISCORD_CHANNEL_ID", "").strip()
    cooldown = int(env.get("ALERT_COOLDOWN_SECONDS", "300"))

    if not token:
        log(f"Alert skipped for {args.metric}: DISCORD_BOT_TOKEN is empty in {ENV_FILE}")
        return

    if not channel_id:
        log(f"Alert skipped for {args.metric}: DISCORD_ALERT_CHANNEL_ID is empty in {ENV_FILE}")
        return

    if not args.force and not check_cooldown(f"{args.metric}_{args.level}", cooldown):
        log(f"Alert skipped for {args.metric} ({args.level}): Cooldown active (< {cooldown}s)")
        return

    send_discord_message(token, channel_id, args.metric, args.level, args.value, args.msg)

if __name__ == "__main__":
    main()
