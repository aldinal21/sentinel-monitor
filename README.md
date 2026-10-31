# Sentinel Monitor (Go)

Lightweight, cross-platform Native System & Hardware Telemetry Monitor untuk Linux (Debian) dan Windows 11.

## Fitur Utama
1. **Live Discord Status Board**: Auto-refresh tiap 30 detik di `#server-health` tanpa spam notifikasi (single message in-place PATCH update, 1 embed per node device).
   - Metrik: CPU load, Suhu APU/CPU/VRM (via sysfs thermal / LibreHardwareMonitor portable), RAM fisik, Swap/Pagefile, Network I/O real-time deltas (DL/UL), Top 5 RAM consumers, dan kapasitas disk fisik.
2. **Discord Critical Alerts**: Engine notifikasi darurat instan ke `#system-alerts` saat resource melampaui batas kritis (RAM >90%, Root/C: >90%, CPU >90%) dengan cooldown otomatis.
3. **Dead Man's Snitch (Cloud Heartbeat)**: Terintegrasi dengan Cronitor cloud heartbeat setiap 30 detik dengan toleransi grace period (3 menit) anti-false-alarm.
4. **Zero-Dependency Native Binary**: Single lightweight binary (~6.6 MB Linux / ~6.9 MB Windows .exe), memory footprint minimal (~10–25 MB RAM).
5. **Silent Windows Background**: Berjalan otomatis di background via Scheduled Task (`RunLevel Highest`) tanpa popup jendela terminal CMD.

## Struktur Project
```text
sentinel-monitor/
├── alert.go              # Evaluasi threshold alert & cooldown manager
├── config.go             # Loader environment & path resolver
├── cronitor.go           # Cloud heartbeat pinger (Dead Man's Snitch)
├── discord.go            # Discord REST API client & status embed builder
├── main.go               # Daemon scheduler, CLI flags (--once), signal handling
├── metrics.go            # Core telemetry collector & aggregate processes
├── metrics_other.go      # Linux syscall attributes
├── metrics_windows.go    # Windows hidden process attributes
├── scripts/
│   ├── create_startup.ps1 # Setup auto-start & Scheduled Task di Windows
│   └── deploy.ps1         # Script deployment lokal di Windows
├── .env.example          # Template konfigurasi environment
├── go.mod
└── README.md
```

## Build

### 1. Build untuk Linux
```bash
go build -ldflags="-s -w" -o sentinel
```

### 2. Cross-Compile untuk Windows dari Linux
```bash
GOOS=windows GOARCH=amd64 go build -ldflags="-H=windowsgui -s -w" -o sentinel.exe
```

## Menjalankan

### Linux (Systemd Service)
```bash
systemctl --user enable --now sentinel.service
```

### Windows (Setup Auto-Start)
Jalankan PowerShell dengan hak Administrator:
```powershell
powershell.exe -ExecutionPolicy Bypass -File scripts\create_startup.ps1
```
