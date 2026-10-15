# Sentinel Monitor (Rust)

Native Host System & Hardware Sentinel Monitor untuk Windows 11 AIO (Prod + Dev + WSLC + Gaming + Streaming) berbasis Rust.

## Fitur Utama
1. **Live Discord Status Board**: Auto-refresh tiap 30 detik di `#server-health` tanpa spam notifikasi (single message in-place update).
   - Metrik: CPU load (Ryzen 7 8700G), Suhu APU/VRM via LibreHardwareMonitor, RAM fisik (24GB), Swap/Pagefile, WSL2 (`vmmem`), Live Network I/O (DL/UL delta), Top 3 RAM consumers, dan kapasitas disk (C:, D:, Z:).
2. **Discord Critical Alerts**: Built-in engine notifikasi instan ke `#system-alerts` saat resource melampaui batas kritis (RAM >90%, Disk D: >93%, CPU >90%) dengan sistem cooldown otomatis (anti-spam).
3. **Dead Man's Snitch (Cloud Heartbeat)**: Terintegrasi dengan Cronitor cloud heartbeat setiap 60 detik.
4. **Zero-Dependency Native Binary**: Single lightweight binary (~5.2 MB) di-compile via Rust, memory footprint minimal (~20 MB), tanpa Python runtime / Glances daemon overhead.
5. **Silent Windows Startup**: Berjalan otomatis di background via User Startup shortcut tanpa pop-up window.

## Struktur Project
```text
sentinel-monitor/
├── Cargo.toml            # Manifest dependensi Rust (sysinfo, reqwest, serde, chrono)
├── src/
│   ├── main.rs           # Daemon scheduler & CLI runner (--once, --alert)
│   ├── config.rs         # Environment loader & path resolver
│   ├── metrics.rs        # Telemetry collector (sysinfo + LibreHardwareMonitor)
│   ├── discord.rs        # Discord REST API client & status embed builder
│   ├── alert.rs          # Alert rules evaluator & cooldown state manager
│   └── cronitor.rs       # Cloud heartbeat pinger
├── scripts/
│   ├── run_background.vbs # Runner silent background VBS
│   └── create_startup.ps1 # Setup auto-start Windows User Startup
├── .env.example          # Template konfigurasi environment
└── README.md
```

## Build & Menjalankan

### 1. Build Binary Release
```bash
cargo build --release
```
Binary output: `target/release/sentinel-monitor.exe`

### 2. Testing Sekali Jalan (--once)
```bash
target/release/sentinel-monitor.exe --once
```

### 3. Setup Auto-start di Windows
Jalankan PowerShell script untuk mendaftarkan shortcut startup:
```powershell
powershell.exe -ExecutionPolicy Bypass -File scripts\create_startup.ps1
```
