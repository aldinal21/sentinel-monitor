package main

import (
	"fmt"
	"math"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/shirou/gopsutil/v4/cpu"
	"github.com/shirou/gopsutil/v4/disk"
	"github.com/shirou/gopsutil/v4/host"
	"github.com/shirou/gopsutil/v4/mem"
	"github.com/shirou/gopsutil/v4/net"
	"github.com/shirou/gopsutil/v4/process"
	"github.com/shirou/gopsutil/v4/sensors"
)

// DiskMetric represents storage utilization for a partition.
type DiskMetric struct {
	Mount   string  `json:"mount"`
	Label   string  `json:"label"`
	TotalGB uint64  `json:"total_gb"`
	UsedGB  uint64  `json:"used_gb"`
	FreeGB  uint64  `json:"free_gb"`
	Percent float64 `json:"percent"`
	IsRoot  bool    `json:"is_root"`
}

// ProcMetric represents a top memory consumer process.
type ProcMetric struct {
	Name  string  `json:"name"`
	MemMB float64 `json:"mem_mb"`
}

// SystemMetrics encapsulates all telemetry collected during one cycle.
type SystemMetrics struct {
	CPULoad     float64      `json:"cpu_percent"`
	Temp        string       `json:"temp"`
	MemUsedGB   float64      `json:"mem_used_gb"`
	MemTotalGB  float64      `json:"mem_total_gb"`
	MemPercent  float64      `json:"mem_percent"`
	SwapUsedGB  float64      `json:"swap_used_gb"`
	SwapTotalGB float64      `json:"swap_total_gb"`
	SwapPercent float64      `json:"swap_percent"`
	Disks       []DiskMetric `json:"disks"`
	Uptime      string       `json:"uptime"`
	DownKB      float64      `json:"down_kb"`
	UpKB        float64      `json:"up_kb"`
	TopProcs    []ProcMetric `json:"top_procs"`
	OSInfo      string       `json:"os_info"`
	Kernel      string       `json:"kernel"`
	CPUModel    string       `json:"cpu_model"`
}

// SystemCollector handles stateful metric collection like network deltas.
type SystemCollector struct {
	mu          sync.Mutex
	lastNetRecv uint64
	lastNetSent uint64
	lastNetTime time.Time
	initialized bool
	osInfo      string
	kernel      string
	cpuModel    string
}

// NewSystemCollector initializes a new collector and primes baseline metrics.
func NewSystemCollector() *SystemCollector {
	c := &SystemCollector{}
	// Prime CPU percent
	_, _ = cpu.Percent(0, false)

	// Prime Network I/O
	if ioCounters, err := net.IOCounters(false); err == nil && len(ioCounters) > 0 {
		c.lastNetRecv = ioCounters[0].BytesRecv
		c.lastNetSent = ioCounters[0].BytesSent
		c.lastNetTime = time.Now()
		c.initialized = true
	}

	// Detect OS and CPU hardware info
	if hi, err := host.Info(); err == nil && hi != nil {
		platform := hi.Platform
		if platform == "" {
			platform = runtime.GOOS
		}
		c.osInfo = fmt.Sprintf("%s %s (%s)", strings.ToUpper(platform[:1])+platform[1:], hi.PlatformVersion, hi.KernelArch)
		c.kernel = hi.KernelVersion
	} else {
		c.osInfo = fmt.Sprintf("%s (%s)", runtime.GOOS, runtime.GOARCH)
	}

	if ci, err := cpu.Info(); err == nil && len(ci) > 0 {
		name := strings.TrimSpace(ci[0].ModelName)
		// Clean repetitive whitespace or trademarks if any
		name = strings.ReplaceAll(name, "(R)", "")
		name = strings.ReplaceAll(name, "(TM)", "")
		name = strings.Join(strings.Fields(name), " ")
		c.cpuModel = name
	} else {
		c.cpuModel = fmt.Sprintf("%d Cores", runtime.NumCPU())
	}

	return c
}

// Collect samples all system telemetry.
func (c *SystemCollector) Collect() *SystemMetrics {
	c.mu.Lock()
	defer c.mu.Unlock()

	// 1. CPU Load
	cpuPercent := 0.0
	if cpuLoads, err := cpu.Percent(0, false); err == nil && len(cpuLoads) > 0 {
		cpuPercent = roundTo1(cpuLoads[0])
	}

	// 2. Memory & Swap
	var memUsedGB, memTotalGB, memPercent float64
	if vm, err := mem.VirtualMemory(); err == nil && vm != nil {
		memTotalGB = roundTo2(float64(vm.Total) / (1024 * 1024 * 1024))
		memUsedGB = roundTo2(float64(vm.Used) / (1024 * 1024 * 1024))
		memPercent = roundTo1(vm.UsedPercent)
	}

	var swapUsedGB, swapTotalGB, swapPercent float64
	if sm, err := mem.SwapMemory(); err == nil && sm != nil {
		swapTotalGB = roundTo2(float64(sm.Total) / (1024 * 1024 * 1024))
		swapUsedGB = roundTo2(float64(sm.Used) / (1024 * 1024 * 1024))
		swapPercent = roundTo1(sm.UsedPercent)
	}

	// 3. Disks
	diskMetrics := collectDisks()

	// 4. Network I/O deltas
	downKB, upKB := c.calculateNetDelta()

	// 5. Top 3 RAM processes
	topProcs := collectTopRAMProcesses()

	// 6. Uptime
	uptimeStr := "N/A"
	if uptimeSecs, err := host.Uptime(); err == nil {
		days := uptimeSecs / 86400
		hours := (uptimeSecs % 86400) / 3600
		mins := (uptimeSecs % 3600) / 60
		if days > 0 {
			uptimeStr = fmt.Sprintf("%dd %dh %dm", days, hours, mins)
		} else {
			uptimeStr = fmt.Sprintf("%dh %dm", hours, mins)
		}
	}

	// 7. Temperature
	temp := getSystemTemperature()

	return &SystemMetrics{
		CPULoad:     cpuPercent,
		Temp:        temp,
		MemUsedGB:   memUsedGB,
		MemTotalGB:  memTotalGB,
		MemPercent:  memPercent,
		SwapUsedGB:  swapUsedGB,
		SwapTotalGB: swapTotalGB,
		SwapPercent: swapPercent,
		Disks:       diskMetrics,
		Uptime:      uptimeStr,
		DownKB:      downKB,
		UpKB:        upKB,
		TopProcs:    topProcs,
		OSInfo:      c.osInfo,
		Kernel:      c.kernel,
		CPUModel:    c.cpuModel,
	}
}

func (c *SystemCollector) calculateNetDelta() (float64, float64) {
	now := time.Now()
	ioCounters, err := net.IOCounters(false)
	if err != nil || len(ioCounters) == 0 {
		return 0.0, 0.0
	}

	currRecv := ioCounters[0].BytesRecv
	currSent := ioCounters[0].BytesSent

	if !c.initialized {
		c.lastNetRecv = currRecv
		c.lastNetSent = currSent
		c.lastNetTime = now
		c.initialized = true
		return 0.0, 0.0
	}

	elapsed := now.Sub(c.lastNetTime).Seconds()
	if elapsed < 0.1 {
		return 0.0, 0.0
	}

	var downKB, upKB float64
	if currRecv >= c.lastNetRecv {
		downKB = (float64(currRecv-c.lastNetRecv) / 1024.0) / elapsed
	}
	if currSent >= c.lastNetSent {
		upKB = (float64(currSent-c.lastNetSent) / 1024.0) / elapsed
	}

	c.lastNetRecv = currRecv
	c.lastNetSent = currSent
	c.lastNetTime = now

	return roundTo1(downKB), roundTo1(upKB)
}

func collectDisks() []DiskMetric {
	partitions, err := disk.Partitions(false)
	if err != nil {
		return nil
	}

	seen := make(map[string]bool)
	var metrics []DiskMetric

	for _, p := range partitions {
		mount := p.Mountpoint

		if runtime.GOOS != "windows" {
			if strings.HasPrefix(mount, "/boot") ||
				strings.HasPrefix(mount, "/sys") ||
				strings.HasPrefix(mount, "/proc") ||
				strings.HasPrefix(mount, "/dev") ||
				strings.HasPrefix(mount, "/run") ||
				strings.HasPrefix(mount, "/var/lib/docker") ||
				strings.HasPrefix(mount, "/var/lib/containers") {
				continue
			}
			switch p.Fstype {
			case "tmpfs", "devtmpfs", "squashfs", "overlay", "iso9660", "autofs", "cgroup", "cgroup2", "pstore", "efivarfs":
				continue
			}
		}

		cleanMount := strings.TrimRight(mount, `\/`)
		if runtime.GOOS != "windows" && cleanMount == "" {
			cleanMount = "/"
		}
		if seen[cleanMount] {
			continue
		}
		seen[cleanMount] = true

		usage, err := disk.Usage(mount)
		if err != nil || usage == nil || usage.Total == 0 {
			continue
		}

		totalGB := usage.Total / (1024 * 1024 * 1024)
		usedGB := usage.Used / (1024 * 1024 * 1024)
		freeGB := usage.Free / (1024 * 1024 * 1024)
		percent := roundTo1(usage.UsedPercent)

		label := formatDiskLabel(cleanMount)
		isRoot := isRootPartition(cleanMount)

		metrics = append(metrics, DiskMetric{
			Mount:   cleanMount,
			Label:   label,
			TotalGB: totalGB,
			UsedGB:  usedGB,
			FreeGB:  freeGB,
			Percent: percent,
			IsRoot:  isRoot,
		})
	}

	return metrics
}

func formatDiskLabel(mount string) string {
	upper := strings.ToUpper(mount)
	if strings.HasPrefix(upper, "C:") || upper == "C" {
		return "C: (KHALID NVMe)"
	}
	if strings.HasPrefix(upper, "D:") || upper == "D" {
		return "D: (SALADIN Scratch)"
	}
	if strings.HasPrefix(upper, "Z:") || upper == "Z" {
		return "Z: (ZULFIQAR Storage)"
	}
	if mount == "/" {
		return "/ (System Root)"
	}
	return mount
}

func isRootPartition(mount string) bool {
	if runtime.GOOS == "windows" {
		upper := strings.ToUpper(mount)
		return strings.HasPrefix(upper, "C:") || upper == "C"
	}
	return mount == "/"
}

func collectTopRAMProcesses() []ProcMetric {
	procs, err := process.Processes()
	if err != nil {
		return nil
	}

	procMap := make(map[string]float64)

	for _, p := range procs {
		name, err := p.Name()
		if err != nil || name == "" {
			continue
		}

		// Filter common noisy/system workers
		switch name {
		case "vmmem", "vmmemWSL", "vmmemwslc-cli-aldinal21",
			"svchost.exe", "svchost", "Memory Compression",
			"System Idle Process", "System":
			continue
		}

		memInfo, err := p.MemoryInfo()
		if err != nil || memInfo == nil {
			continue
		}

		memMB := float64(memInfo.RSS) / (1024.0 * 1024.0)
		procMap[name] += memMB
	}

	type procItem struct {
		name  string
		memMB float64
	}

	var items []procItem
	for name, memMB := range procMap {
		if memMB >= 5.0 {
			items = append(items, procItem{name: name, memMB: memMB})
		}
	}

	sort.Slice(items, func(i, j int) bool {
		return items[i].memMB > items[j].memMB
	})

	var result []ProcMetric
	for i := 0; i < len(items) && i < 5; i++ {
		result = append(result, ProcMetric{
			Name:  items[i].name,
			MemMB: roundTo1(items[i].memMB),
		})
	}
	return result
}

func getSystemTemperature() string {
	// 1. Try gopsutil sensors
	if temps, err := sensors.SensorsTemperatures(); err == nil && len(temps) > 0 {
		var fallback float64
		for _, s := range temps {
			if s.Temperature <= 0 || math.IsNaN(s.Temperature) {
				continue
			}
			key := strings.ToLower(s.SensorKey)
			if strings.Contains(key, "package") || strings.Contains(key, "pkg") ||
				strings.Contains(key, "coretemp") || strings.Contains(key, "cpu") {
				return fmt.Sprintf("%.0f°C", s.Temperature)
			}
			if fallback == 0 {
				fallback = s.Temperature
			}
		}
		if fallback > 0 {
			return fmt.Sprintf("%.0f°C", fallback)
		}
	}

	// 2. Linux fallback: /sys/class/thermal
	if runtime.GOOS == "linux" {
		if entries, err := os.ReadDir("/sys/class/thermal"); err == nil {
			var fallback float64
			for _, entry := range entries {
				if !strings.HasPrefix(entry.Name(), "thermal_zone") {
					continue
				}
				zonePath := filepath.Join("/sys/class/thermal", entry.Name())
				typeBytes, _ := os.ReadFile(filepath.Join(zonePath, "type"))
				tempBytes, _ := os.ReadFile(filepath.Join(zonePath, "temp"))

				typeName := strings.TrimSpace(string(typeBytes))
				tempStr := strings.TrimSpace(string(tempBytes))

				if raw, err := strconv.ParseFloat(tempStr, 64); err == nil && raw > 0 {
					c := raw / 1000.0
					if typeName == "x86_pkg_temp" || strings.Contains(typeName, "pkg") || strings.Contains(typeName, "cpu") {
						return fmt.Sprintf("%.0f°C", c)
					}
					if fallback == 0 {
						fallback = c
					}
				}
			}
			if fallback > 0 {
				return fmt.Sprintf("%.0f°C", fallback)
			}
		}
	}

	// 3. Windows fallback: LibreHardwareMonitor via PowerShell
	if runtime.GOOS == "windows" {
		candidates := []string{
			filepath.Join(".", "LibreHardwareMonitorLib.dll"),
			`C:\Users\aldinal21\Apps\LibreHardwareMonitor\LibreHardwareMonitorLib.dll`,
			`C:\Program Files\LibreHardwareMonitor\LibreHardwareMonitorLib.dll`,
		}
		if exe, err := os.Executable(); err == nil {
			candidates = append([]string{filepath.Join(filepath.Dir(exe), "LibreHardwareMonitorLib.dll")}, candidates...)
		}

		var dllPath string
		for _, p := range candidates {
			if _, err := os.Stat(p); err == nil {
				dllPath = p
				break
			}
		}

		if dllPath != "" {
			psCmd := fmt.Sprintf(
				`Add-Type -Path '%s'; $c = New-Object LibreHardwareMonitor.Hardware.Computer; $c.IsCpuEnabled = $true; $c.IsGpuEnabled = $true; $c.Open(); foreach ($h in $c.Hardware) { $h.Update(); foreach ($s in $h.Sensors) { if ($s.SensorType -eq [LibreHardwareMonitor.Hardware.SensorType]::Temperature) { Write-Output $s.Value } } }; $c.Close()`,
				dllPath,
			)
			cmd := exec.Command("powershell.exe", "-NoProfile", "-NonInteractive", "-Command", psCmd)
			cmd.SysProcAttr = getSysProcAttr()
			if out, err := cmd.Output(); err == nil {
				lines := strings.Split(string(out), "\n")
				for _, line := range lines {
					trimmed := strings.TrimSpace(line)
					if val, err := strconv.ParseFloat(trimmed, 64); err == nil && val > 0 {
						return fmt.Sprintf("%.0f°C", val)
					}
				}
			}
		}
	}

	return "N/A"
}

func roundTo1(v float64) float64 {
	return math.Round(v*10) / 10
}

func roundTo2(v float64) float64 {
	return math.Round(v*100) / 100
}
