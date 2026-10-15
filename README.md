# Sentinel Monitor

Host System & Hardware Sentinel Monitor untuk Windows 11 AIO (Prod + Dev + WSLC + Gaming + Streaming).

## Fitur Utama
1. **Live Discord Status Board**: Auto-refresh tiap 30 detik di `#server-health` tanpa spam notifikasi.
   - Metrik: CPU load (Ryzen 7 8700G), Suhu APU/VRM, RAM fisik (24GB), Swap, WSL2 (`vmmem`), Live Network I/O (DL/UL), Top 3 RAM consumers, dan kapasitas disk (C:, D:, Z:).
2. **Discord Critical Alerts**: Push notifikasi instan ke `#system-alerts` saat resource melampaui batas kritis (RAM >90%, Disk D: >93%, CPU >90%).
3. **Dead Man's Snitch (Cloud Heartbeat)**: Terintegrasi dengan Cronitor cloud heartbeat. Memberikan notifikasi saat PC kehilangan daya (listrik padam) atau koneksi ISP terputus saat berada di luar.
4. **Silent Windows Startup**: Berjalan di background saat Windows boot tanpa pop-up window terminal.

## Struktur Project
```text
sentinel-monitor/
├── .env.example          # Template konfigurasi environment
├── config/
│   └── glances.conf      # Konfigurasi threshold metrik & trigger Glances
├── scripts/
│   ├── run_background.vbs # Runner silent background VBS
│   ├── create_startup.ps1 # Setup auto-start Windows User Startup
│   ├── start-web.bat     # Launcher Glances Web GUI
│   └── start-tui.bat     # Launcher Glances Terminal UI
├── src/
│   ├── status_board.py   # Daemon live status board & Cronitor pinger
│   └── send_alert.py     # Dispatcher notifikasi alert insiden Discord
├── pyproject.toml        # Dependensi proyek via uv
└── README.md
```

## Setup & Instalasi
1. Pasang dependensi via `uv`:
   ```bash
   uv pip install -e .
   ```
2. Buat file `.env` dari `.env.example` dan isi token bot Discord serta key Cronitor.
3. Jalankan startup script:
   ```powershell
   powershell.exe -ExecutionPolicy Bypass -File scripts\create_startup.ps1
   ```
