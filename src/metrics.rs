use serde::Serialize;
use std::time::Instant;
use sysinfo::{CpuRefreshKind, Disks, Networks, RefreshKind, System};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use std::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize)]
pub struct DiskMetric {
    pub mount: String,
    pub total_gb: u64,
    pub used_gb: u64,
    pub free_gb: u64,
    pub percent: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcMetric {
    pub name: String,
    pub mem_mb: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub temp: String,
    pub mem_used_gb: f32,
    pub mem_percent: f32,
    pub mem_total_gb: f32,
    pub swap_percent: f32,
    pub disks: Vec<DiskMetric>,
    pub uptime: String,
    pub down_kb: f32,
    pub up_kb: f32,
    pub top_procs: Vec<ProcMetric>,
}

pub struct SystemCollector {
    sys: System,
    disks: Disks,
    networks: Networks,
    last_net: Option<(u64, u64)>,
    last_net_time: Instant,
}

impl SystemCollector {
    pub fn new() -> Self {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                .with_memory(sysinfo::MemoryRefreshKind::nothing().with_ram().with_swap())
                .with_processes(sysinfo::ProcessRefreshKind::nothing().with_memory()),
        );

        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        Self {
            sys,
            disks,
            networks,
            last_net: None,
            last_net_time: Instant::now(),
        }
    }

    pub fn collect(&mut self) -> SystemMetrics {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        self.disks.refresh(true);
        self.networks.refresh(true);

        let cpu_percent = self.sys.global_cpu_usage();

        // Memory
        let mem_total_gb = self.sys.total_memory() as f32 / (1024.0 * 1024.0 * 1024.0);
        let mem_used_gb = self.sys.used_memory() as f32 / (1024.0 * 1024.0 * 1024.0);
        let mem_percent = if mem_total_gb > 0.0 {
            (mem_used_gb / mem_total_gb) * 100.0
        } else {
            0.0
        };

        let swap_total = self.sys.total_swap();
        let swap_used = self.sys.used_swap();
        let swap_percent = if swap_total > 0 {
            (swap_used as f32 / swap_total as f32) * 100.0
        } else {
            0.0
        };

        // Disks
        let mut disk_metrics = Vec::new();
        for d in &self.disks {
            let total = d.total_space();
            if total == 0 {
                continue;
            }
            let available = d.available_space();
            let used = total.saturating_sub(available);
            let percent = if total > 0 {
                (used as f64 / total as f64) * 100.0
            } else {
                0.0
            };

            let mount = d.mount_point().to_string_lossy().to_string();
            #[cfg(not(target_os = "windows"))]
            if mount.starts_with("/boot")
                || mount.starts_with("/sys")
                || mount.starts_with("/proc")
                || mount.starts_with("/dev")
                || mount.starts_with("/run")
            {
                continue;
            }
            #[cfg(target_os = "windows")]
            let clean_mount = mount.trim_end_matches('\\').to_string();
            #[cfg(not(target_os = "windows"))]
            let clean_mount = mount;

            disk_metrics.push(DiskMetric {
                mount: clean_mount,
                total_gb: (total as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64,
                used_gb: (used as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64,
                free_gb: (available as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64,
                percent: ((percent * 10.0).round() / 10.0) as f32,
            });
        }

        // Network delta
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_net_time).as_secs_f32().max(0.1);

        let mut total_rx = 0u64;
        let mut total_tx = 0u64;
        for (_, net) in &self.networks {
            total_rx += net.total_received();
            total_tx += net.total_transmitted();
        }

        let (down_kb, up_kb) = if let Some((prev_rx, prev_tx)) = self.last_net {
            let rx_delta = total_rx.saturating_sub(prev_rx) as f32 / 1024.0;
            let tx_delta = total_tx.saturating_sub(prev_tx) as f32 / 1024.0;
            (rx_delta / elapsed, tx_delta / elapsed)
        } else {
            (0.0, 0.0)
        };

        self.last_net = Some((total_rx, total_tx));
        self.last_net_time = now;

        // Top processes
        let mut proc_map: std::collections::HashMap<String, f32> = std::collections::HashMap::new();

        for p in self.sys.processes().values() {
            #[cfg(not(target_os = "windows"))]
            if p.thread_kind().is_some() {
                continue;
            }

            let name = p.name().to_string_lossy().to_string();
            if name == "vmmem"
                || name == "vmmemWSL"
                || name == "vmmemwslc-cli-aldinal21"
                || name.starts_with("svchost")
                || name.starts_with("Memory Compression")
            {
                continue;
            }

            let mem_mb = p.memory() as f32 / (1024.0 * 1024.0);
            *proc_map.entry(name).or_insert(0.0) += mem_mb;
        }

        let mut procs: Vec<ProcMetric> = proc_map
            .into_iter()
            .filter(|(_, mem)| *mem >= 5.0)
            .map(|(name, mem_mb)| ProcMetric { name, mem_mb })
            .collect();

        procs.sort_by(|a, b| b.mem_mb.partial_cmp(&a.mem_mb).unwrap_or(std::cmp::Ordering::Equal));
        let top_procs = procs.into_iter().take(3).collect();

        // Uptime
        let uptime_secs = System::uptime();
        let days = uptime_secs / 86400;
        let hours = (uptime_secs % 86400) / 3600;
        let mins = (uptime_secs % 3600) / 60;
        let uptime_str = if days > 0 {
            format!("{}d {}h {}m", days, hours, mins)
        } else {
            format!("{}h {}m", hours, mins)
        };

        let temp = Self::get_system_temp();

        SystemMetrics {
            cpu_percent: (cpu_percent * 10.0).round() / 10.0,
            temp,
            mem_used_gb: (mem_used_gb * 100.0).round() / 100.0,
            mem_percent: (mem_percent * 10.0).round() / 10.0,
            mem_total_gb: (mem_total_gb * 100.0).round() / 100.0,
            swap_percent: (swap_percent * 10.0).round() / 10.0,
            disks: disk_metrics,
            uptime: uptime_str,
            down_kb,
            up_kb,
            top_procs,
        }
    }

    #[cfg(target_os = "windows")]
    fn get_system_temp() -> String {
        let dll_path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("LibreHardwareMonitorLib.dll")))
            .filter(|p| p.exists())
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Users\aldinal21\Apps\LibreHardwareMonitor\LibreHardwareMonitorLib.dll"));

        let ps_cmd = format!(
            r#"Add-Type -Path '{}'; $c = New-Object LibreHardwareMonitor.Hardware.Computer; $c.IsGpuEnabled = $true; $c.Open(); foreach ($h in $c.Hardware) {{ $h.Update(); foreach ($s in $h.Sensors) {{ if ($s.SensorType -eq [LibreHardwareMonitor.Hardware.SensorType]::Temperature) {{ Write-Output $s.Value }} }} }}; $c.Close()"#,
            dll_path.display()
        );

        match Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
            .output()
        {
            Ok(out) if out.status.success() => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    if let Ok(val) = trimmed.parse::<f32>() {
                        if val > 0.0 {
                            return format!("{:.0}°C", val);
                        }
                    }
                }
            }
            _ => {}
        }
        "N/A".to_string()
    }

    #[cfg(not(target_os = "windows"))]
    fn get_system_temp() -> String {
        if let Ok(entries) = std::fs::read_dir("/sys/class/thermal") {
            let mut fallback_temp: Option<f32> = None;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.file_name().unwrap_or_default().to_string_lossy().starts_with("thermal_zone") {
                    let type_path = path.join("type");
                    let temp_path = path.join("temp");
                    let type_name = std::fs::read_to_string(type_path).unwrap_or_default().trim().to_string();
                    if let Ok(temp_str) = std::fs::read_to_string(temp_path) {
                        if let Ok(raw) = temp_str.trim().parse::<f32>() {
                            let c = raw / 1000.0;
                            if type_name == "x86_pkg_temp" || type_name.contains("pkg") || type_name.contains("cpu") {
                                return format!("{:.0}°C", c);
                            }
                            if fallback_temp.is_none() {
                                fallback_temp = Some(c);
                            }
                        }
                    }
                }
            }
            if let Some(t) = fallback_temp {
                return format!("{:.0}°C", t);
            }
        }
        "N/A".to_string()
    }
}
