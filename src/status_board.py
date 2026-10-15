import os
import sys
import time
import json
from pathlib import Path
from urllib import request, error
import psutil

BASE_DIR = Path(__file__).resolve().parent.parent
ENV_FILE = BASE_DIR / ".env"
STATUS_FILE = BASE_DIR / ".status_message_id.json"
LOG_FILE = BASE_DIR / "status_board.log"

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

def get_status_message_id() -> str:
    if STATUS_FILE.exists():
        try:
            with open(STATUS_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                return data.get("message_id", "")
        except Exception:
            return ""
    return ""

def save_status_message_id(message_id: str):
    try:
        with open(STATUS_FILE, "w", encoding="utf-8") as f:
            json.dump({"message_id": message_id}, f)
    except Exception as e:
        log(f"Failed to save status message ID: {e}")

_last_net = None
_last_net_time = 0.0

def get_network_rates():
    global _last_net, _last_net_time
    now = time.time()
    net = psutil.net_io_counters()
    
    if _last_net is None or (now - _last_net_time) <= 0:
        _last_net = net
        _last_net_time = now
        return {"down_kb": 0.0, "up_kb": 0.0}

    dt = now - _last_net_time
    down_rate = (net.bytes_recv - _last_net.bytes_recv) / dt / 1024
    up_rate = (net.bytes_sent - _last_net.bytes_sent) / dt / 1024

    _last_net = net
    _last_net_time = now
    return {
        "down_kb": round(max(0.0, down_rate), 1),
        "up_kb": round(max(0.0, up_rate), 1)
    }

def get_top_processes():
    procs = []
    for p in psutil.process_iter(['name', 'cpu_percent', 'memory_info']):
        try:
            name = p.info['name'] or 'unknown'
            mem_mb = (p.info['memory_info'].rss / (1024**2)) if p.info['memory_info'] else 0
            procs.append({
                "name": name,
                "mem_mb": mem_mb
            })
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass
    
    procs.sort(key=lambda x: x["mem_mb"], reverse=True)
    return procs[:3]

def get_gpu_temp():
    try:
        import subprocess
        ps_cmd = (
            "Add-Type -Path 'C:\\Users\\aldinal21\\Apps\\LibreHardwareMonitor\\LibreHardwareMonitorLib.dll'; "
            "$c = New-Object LibreHardwareMonitor.Hardware.Computer; $c.IsGpuEnabled = $true; $c.Open(); "
            "foreach ($h in $c.Hardware) { $h.Update(); foreach ($s in $h.Sensors) { "
            "if ($s.SensorType -eq [LibreHardwareMonitor.Hardware.SensorType]::Temperature) { Write-Output $s.Value } } }; "
            "$c.Close()"
        )
        res = subprocess.run(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", ps_cmd],
            capture_output=True, text=True, timeout=5
        )
        val = res.stdout.strip().split("\n")[0].strip()
        if val and val.replace(".", "", 1).isdigit():
            return f"{float(val):.0f}°C (APU/VRM)"
    except Exception:
        pass
    return "N/A"

def get_system_metrics() -> dict:
    cpu_percent = psutil.cpu_percent(interval=1)
    mem = psutil.virtual_memory()
    swap = psutil.swap_memory()
    
    # Disks
    disks = {}
    for part in psutil.disk_partitions(all=False):
        if "fixed" in part.opts or part.fstype:
            try:
                usage = psutil.disk_usage(part.mountpoint)
                disks[part.mountpoint] = {
                    "total_gb": round(usage.total / (1024**3), 1),
                    "used_gb": round(usage.used / (1024**3), 1),
                    "free_gb": round(usage.free / (1024**3), 1),
                    "percent": usage.percent
                }
            except Exception:
                pass

    # WSL process memory
    wsl_mem_mb = 0
    wsl_found = False
    for p in psutil.process_iter(['name', 'memory_info']):
        try:
            pname = p.info['name'] or ''
            if 'vmmem' in pname.lower():
                wsl_found = True
                mem_bytes = p.info['memory_info'].rss if p.info['memory_info'] else 0
                wsl_mem_mb += round(mem_bytes / (1024**2), 1)
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass

    # Uptime
    boot_time = psutil.boot_time()
    uptime_secs = int(time.time() - boot_time)
    hours, remainder = divmod(uptime_secs, 3600)
    minutes, _ = divmod(remainder, 60)
    uptime_str = f"{hours}h {minutes}m"

    return {
        "cpu_percent": cpu_percent,
        "mem_percent": mem.percent,
        "mem_used_gb": round(mem.used / (1024**3), 2),
        "mem_total_gb": round(mem.total / (1024**3), 2),
        "swap_percent": swap.percent,
        "disks": disks,
        "wsl_active": wsl_found,
        "wsl_mem_mb": wsl_mem_mb,
        "uptime": uptime_str,
        "net": get_network_rates(),
        "top_procs": get_top_processes(),
        "temp": get_gpu_temp()
    }

def format_embed(metrics: dict) -> dict:
    mem_p = metrics["mem_percent"]
    cpu_p = metrics["cpu_percent"]

    if mem_p > 90 or cpu_p > 90:
        status_badge = "🔴 CRITICAL"
        color = 0xED4245
    elif mem_p > 80 or cpu_p > 80:
        status_badge = "🟡 ELEVATED"
        color = 0xFEE75C
    else:
        status_badge = "🟢 ONLINE"
        color = 0x57F287

    now_ts = int(time.time())
    last_update_str = f"<t:{now_ts}:R>"

    disk_lines = []
    for mount, d in metrics["disks"].items():
        warn = "⚠️ " if d["percent"] > 85 else ""
        disk_lines.append(f"{warn}**{mount}**: `{d['used_gb']}/{d['total_gb']} GB` ({d['percent']}%) | Free: `{d['free_gb']} GB`")
    disk_text = "\n".join(disk_lines) if disk_lines else "None detected"

    wsl_text = f"Active (`{metrics['wsl_mem_mb']} MB` RAM)" if metrics["wsl_active"] else "Inactive / Idle"

    proc_lines = []
    for p in metrics.get("top_procs", []):
        proc_lines.append(f"• `{p['name']}`: `{p['mem_mb']:.0f} MB`")
    proc_text = "\n".join(proc_lines) if proc_lines else "None"

    net_info = metrics.get("net", {"down_kb": 0.0, "up_kb": 0.0})
    net_text = f"⬇️ `{net_info['down_kb']} KB/s` | ⬆️ `{net_info['up_kb']} KB/s`"
    temp_text = metrics.get("temp", "N/A")

    return {
        "title": f"🖥️ Host Status: {status_badge}",
        "description": f"**Pulse:** Updated {last_update_str} • *If older than 1 min, host is OFFLINE/DOWN*",
        "color": color,
        "fields": [
            {
                "name": "⚡ CPU & Temp",
                "value": f"Load: `{metrics['cpu_percent']}%` (Ryzen 7 8700G)\nTemp: `{temp_text}`\nUptime: `{metrics['uptime']}`",
                "inline": True
            },
            {
                "name": "🧠 RAM & Pagefile",
                "value": f"RAM: `{metrics['mem_used_gb']}/{metrics['mem_total_gb']} GB` ({metrics['mem_percent']}%)\nSwap: `{metrics['swap_percent']}%`",
                "inline": True
            },
            {
                "name": "🌐 Network I/O",
                "value": net_text,
                "inline": True
            },
            {
                "name": "🐧 WSL2 (vmmem)",
                "value": wsl_text,
                "inline": True
            },
            {
                "name": "🔥 Top RAM Consumers",
                "value": proc_text,
                "inline": True
            },
            {
                "name": "💾 Physical Storage",
                "value": disk_text,
                "inline": False
            }
        ],
        "footer": {
            "text": "Auto-refreshes every 30s • Sentinel Monitor Engine"
        },
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    }

def update_discord_status(token: str, channel_id: str, message_id: str, embed: dict) -> str:
    headers = {
        "Authorization": f"Bot {token}",
        "Content-Type": "application/json",
        "User-Agent": "SentinelStatusBoard/1.0"
    }

    payload = {"embeds": [embed]}
    data = json.dumps(payload).encode("utf-8")

    if message_id:
        edit_url = f"https://discord.com/api/v10/channels/{channel_id}/messages/{message_id}"
        req = request.Request(edit_url, data=data, headers=headers, method="PATCH")
        try:
            with request.urlopen(req, timeout=10) as resp:
                if resp.status == 200:
                    return message_id
        except error.HTTPError as e:
            if e.code == 404:
                log("Existing status message not found (404). Creating new one...")
            else:
                log(f"Failed to edit message: HTTP {e.code}")
                return message_id
        except Exception as e:
            log(f"Connection error editing message: {e}")
            return message_id

    post_url = f"https://discord.com/api/v10/channels/{channel_id}/messages"
    req = request.Request(post_url, data=data, headers=headers, method="POST")
    try:
        with request.urlopen(req, timeout=10) as resp:
            resp_body = json.loads(resp.read().decode("utf-8"))
            new_id = resp_body.get("id", "")
            if new_id:
                save_status_message_id(new_id)
                log(f"Created new persistent status message ID: {new_id}")
            return new_id
    except Exception as e:
        log(f"Failed to create new status message: {e}")
        return ""

def ping_cronitor(ping_url: str):
    if not ping_url:
        return
    try:
        req = request.Request(ping_url, headers={"User-Agent": "SentinelHeartbeat/1.0"})
        with request.urlopen(req, timeout=5):
            pass
    except Exception:
        pass

def main():
    once = "--once" in sys.argv
    env = load_env()
    token = env.get("DISCORD_BOT_TOKEN", "").strip()
    channel_id = env.get("DISCORD_STATUS_CHANNEL_ID", "").strip() or env.get("DISCORD_CHANNEL_ID", "").strip()
    ping_url = env.get("CRONITOR_PING_URL", "").strip()

    if not token or not channel_id:
        log("Missing DISCORD_BOT_TOKEN or DISCORD_STATUS_CHANNEL_ID in .env")
        sys.exit(1)

    log("Starting Live Status Board updater...")
    message_id = get_status_message_id()
    last_ping_time = 0.0

    while True:
        try:
            now = time.time()
            if now - last_ping_time >= 60:
                ping_cronitor(ping_url)
                last_ping_time = now

            metrics = get_system_metrics()
            embed = format_embed(metrics)
            message_id = update_discord_status(token, channel_id, message_id, embed)
        except Exception as e:
            log(f"Error in updater loop: {e}")

        if once:
            break
        time.sleep(30)

if __name__ == "__main__":
    main()
