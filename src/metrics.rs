use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Instant;
use sysinfo::{Disks, Networks, System};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct DiskMetric {
    pub mount: String,
    pub total_gb: f32,
    pub used_gb: f32,
    pub free_gb: f32,
    pub percent: f32,
}

#[derive(Debug, Clone)]
pub struct ProcMetric {
    pub name: String,
    pub mem_mb: f32,
}

#[derive(Debug, Clone)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub mem_percent: f32,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    pub swap_percent: f32,
    pub disks: Vec<DiskMetric>,
    pub wslc_active: bool,
    pub wslc_mem_mb: f32,
    pub wslc_containers: Vec<String>,
    pub uptime: String,
    pub down_kb: f32,
    pub up_kb: f32,
    pub top_procs: Vec<ProcMetric>,
    pub temp: String,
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
        let mut sys = System::new_all();
        sys.refresh_all();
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
        self.sys.refresh_all();
        self.disks.refresh(true);
        self.networks.refresh(true);

        // CPU
        let cpu_percent = self.sys.global_cpu_usage();

        // Memory
        let total_mem = self.sys.total_memory() as f32;
        let used_mem = self.sys.used_memory() as f32;
        let mem_percent = if total_mem > 0.0 {
            (used_mem / total_mem) * 100.0
        } else {
            0.0
        };
        let mem_total_gb = total_mem / (1024.0 * 1024.0 * 1024.0);
        let mem_used_gb = used_mem / (1024.0 * 1024.0 * 1024.0);

        // Swap / Pagefile
        let total_swap = self.sys.total_swap() as f32;
        let used_swap = self.sys.used_swap() as f32;
        let swap_percent = if total_swap > 0.0 {
            (used_swap / total_swap) * 100.0
        } else {
            0.0
        };

        // Disks
        let mut disk_metrics = Vec::new();
        for disk in &self.disks {
            let total = disk.total_space() as f32;
            let available = disk.available_space() as f32;
            let used = total - available;
            let percent = if total > 0.0 { (used / total) * 100.0 } else { 0.0 };

            let mount = disk.mount_point().to_string_lossy().to_string();
            // Clean Windows path (e.g. C:\ -> C:)
            let clean_mount = mount.trim_end_matches('\\').to_string();

            disk_metrics.push(DiskMetric {
                mount: if clean_mount.is_empty() { mount } else { clean_mount },
                total_gb: (total / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0,
                used_gb: (used / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0,
                free_gb: (available / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0,
                percent: (percent * 10.0).round() / 10.0,
            });
        }
        // Sort disks alphabetically (C:, D:, Z:)
        disk_metrics.sort_by(|a, b| a.mount.cmp(&b.mount));

        // Network rates
        let now = Instant::now();
        let mut total_rx = 0u64;
        let mut total_tx = 0u64;
        for (_iface, data) in &self.networks {
            total_rx += data.total_received();
            total_tx += data.total_transmitted();
        }

        let dt = now.duration_since(self.last_net_time).as_secs_f32();
        let (down_kb, up_kb) = if let Some((prev_rx, prev_tx)) = self.last_net {
            if dt > 0.0 {
                let rx_diff = total_rx.saturating_sub(prev_rx) as f32;
                let tx_diff = total_tx.saturating_sub(prev_tx) as f32;
                (
                    ((rx_diff / dt / 1024.0) * 10.0).round() / 10.0,
                    ((tx_diff / dt / 1024.0) * 10.0).round() / 10.0,
                )
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };
        self.last_net = Some((total_rx, total_tx));
        self.last_net_time = now;

        // WSLC containers & memory
        let wslc_containers = Self::get_wslc_containers();
        let mut wslc_active = !wslc_containers.is_empty();
        let mut wslc_mem_mb = 0.0f32;

        if let Some(mb) = Self::get_vmmem_memory() {
            wslc_active = true;
            wslc_mem_mb = mb.round();
        }

        // Top processes
        let mut procs: Vec<ProcMetric> = Vec::new();

        for (_pid, proc_info) in self.sys.processes() {
            let name = proc_info.name().to_string_lossy().to_string();
            let mem = proc_info.memory();

            // Ignore vmmem from sysinfo because Windows limits permissions for Hyper-V processes in sysinfo
            if name.to_lowercase().contains("vmmem") {
                continue;
            }

            let mem_mb = mem as f32 / (1024.0 * 1024.0);
            if mem_mb >= 10.0 {
                procs.push(ProcMetric {
                    name,
                    mem_mb: mem_mb.round(),
                });
            }
        }

        // Add WSLC VM memory if active
        if wslc_active && wslc_mem_mb >= 10.0 {
            procs.push(ProcMetric {
                name: "vmmemwslc".to_string(),
                mem_mb: wslc_mem_mb,
            });
        }

        procs.sort_by(|a, b| b.mem_mb.partial_cmp(&a.mem_mb).unwrap_or(std::cmp::Ordering::Equal));
        let top_procs = procs.into_iter().take(3).collect();

        // Uptime
        let uptime_secs = System::uptime();
        let hours = uptime_secs / 3600;
        let minutes = (uptime_secs % 3600) / 60;
        let uptime_str = format!("{}h {}m", hours, minutes);

        // Hardware temp
        let temp = Self::get_gpu_temp();

        SystemMetrics {
            cpu_percent: (cpu_percent * 10.0).round() / 10.0,
            mem_percent: (mem_percent * 10.0).round() / 10.0,
            mem_used_gb: (mem_used_gb * 100.0).round() / 100.0,
            mem_total_gb: (mem_total_gb * 100.0).round() / 100.0,
            swap_percent: (swap_percent * 10.0).round() / 10.0,
            disks: disk_metrics,
            wslc_active,
            wslc_mem_mb,
            wslc_containers,
            uptime: uptime_str,
            down_kb,
            up_kb,
            top_procs,
            temp,
        }
    }

    fn get_vmmem_memory() -> Option<f32> {
        let mut cmd = Command::new("tasklist");
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.args(["/FO", "CSV", "/FI", "IMAGENAME eq vmmem*"]);
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if line.to_lowercase().contains("vmmem") {
                let parts: Vec<&str> = line.split(',').collect();
                if parts.len() >= 5 {
                    let mem_str = parts[4].trim_matches('"').trim();
                    let digits: String = mem_str.chars().filter(|c| c.is_ascii_digit()).collect();
                    if let Ok(kb) = digits.parse::<f32>() {
                        return Some(kb / 1024.0);
                    }
                }
            }
        }
        None
    }

    fn get_wslc_containers() -> Vec<String> {
        let mut cmd = Command::new("wslc");
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.arg("list");
        let out = match cmd.output() {
            Ok(o) => o,
            Err(_) => return Vec::new(),
        };
        if !out.status.success() {
            return Vec::new();
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut containers = Vec::new();
        let lines: Vec<&str> = stdout.lines().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if lines.len() > 1 {
            for line in &lines[1..] {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if let Some(last) = fields.last() {
                    containers.push(last.to_string());
                }
            }
        }
        containers
    }

    fn get_gpu_temp() -> String {
        let ps_cmd = r#"Add-Type -Path 'C:\Users\aldinal21\Apps\LibreHardwareMonitor\LibreHardwareMonitorLib.dll'; $c = New-Object LibreHardwareMonitor.Hardware.Computer; $c.IsGpuEnabled = $true; $c.Open(); foreach ($h in $c.Hardware) { $h.Update(); foreach ($s in $h.Sensors) { if ($s.SensorType -eq [LibreHardwareMonitor.Hardware.SensorType]::Temperature) { Write-Output $s.Value } } }; $c.Close()"#;

        match Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-NonInteractive", "-Command", ps_cmd])
            .output()
        {
            Ok(out) if out.status.success() => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(first_line) = stdout.lines().next() {
                    let trimmed = first_line.trim();
                    if let Ok(val) = trimmed.parse::<f32>() {
                        return format!("{:.0}°C (APU/VRM)", val);
                    }
                }
            }
            _ => {}
        }
        "N/A".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wslc_detection() {
        let mem = SystemCollector::get_vmmem_memory();
        println!("wslc vmmem memory: {:?}", mem);
        let containers = SystemCollector::get_wslc_containers();
        println!("wslc containers: {:?}", containers);
    }
}
