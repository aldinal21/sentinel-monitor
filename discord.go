package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"strings"
	"time"
)

// DiscordField represents an embed field in Discord API.
type DiscordField struct {
	Name   string `json:"name"`
	Value  string `json:"value"`
	Inline bool   `json:"inline"`
}

// DiscordFooter represents an embed footer in Discord API.
type DiscordFooter struct {
	Text string `json:"text"`
}

// DiscordEmbed represents a rich embed in Discord API.
type DiscordEmbed struct {
	Title       string         `json:"title"`
	Description string         `json:"description"`
	Color       int            `json:"color"`
	Fields      []DiscordField `json:"fields"`
	Footer      DiscordFooter  `json:"footer"`
	Timestamp   string         `json:"timestamp"`
}

// DiscordMessagePayload represents the JSON body sent to Discord channels.
type DiscordMessagePayload struct {
	Content string         `json:"content,omitempty"`
	Embeds  []DiscordEmbed `json:"embeds"`
}

// DiscordClient handles communication with Discord REST API v10.
type DiscordClient struct {
	httpClient *http.Client
	config     *Config
}

// NewDiscordClient instantiates a Discord client with a 10s timeout.
func NewDiscordClient(cfg *Config) *DiscordClient {
	return &DiscordClient{
		httpClient: &http.Client{Timeout: 10 * time.Second},
		config:     cfg,
	}
}

// BuildStatusEmbed builds the rich embed status board from current metrics.
func (d *DiscordClient) BuildStatusEmbed(m *SystemMetrics) DiscordEmbed {
	isCritical := m.CPULoad >= 90.0 || m.MemPercent >= 90.0
	isWarning := m.CPULoad >= 75.0 || m.MemPercent >= 80.0

	for _, disk := range m.Disks {
		if disk.IsRoot {
			if disk.Percent >= 90.0 {
				isCritical = true
			} else if disk.Percent >= 80.0 {
				isWarning = true
			}
		}
	}

	statusBadge := "🟢 HEALTHY"
	color := 0x57F287

	if isCritical {
		statusBadge = "🔴 CRITICAL"
		color = 0xED4245
	} else if isWarning {
		statusBadge = "🟡 WARNING"
		color = 0xFEE75C
	}

	// Format storage section
	var diskLines []string
	for _, disk := range m.Disks {
		warn := ""
		if disk.Percent > 85.0 {
			warn = "⚠️ "
		}
		diskLines = append(diskLines, fmt.Sprintf(
			"%s**%s**: `%d/%d GB` (%.1f%%) • Free: `%d GB`",
			warn, disk.Label, disk.UsedGB, disk.TotalGB, disk.Percent, disk.FreeGB,
		))
	}
	diskText := "None detected"
	if len(diskLines) > 0 {
		diskText = strings.Join(diskLines, "\n")
	}

	// Format top processes
	var procLines []string
	for _, p := range m.TopProcs {
		procLines = append(procLines, fmt.Sprintf("• `%s`: `%.0f MB`", p.Name, p.MemMB))
	}
	procText := "None"
	if len(procLines) > 0 {
		procText = strings.Join(procLines, "\n")
	}

	netText := fmt.Sprintf("⬇️ `%.1f KB/s`\n⬆️ `%.1f KB/s`", m.DownKB, m.UpKB)
	lastUpdateStr := fmt.Sprintf("<t:%d:R>", time.Now().Unix())

	cpuFieldName := "⚡ CPU & Temp"
	cpuValue := fmt.Sprintf("Load: `%.1f%%`\nTemp: `%s`\nUptime: `%s`", m.CPULoad, m.Temp, m.Uptime)
	if m.Temp == "" || m.Temp == "N/A" {
		cpuFieldName = "⚡ CPU Load"
		cpuValue = fmt.Sprintf("Load: `%.1f%%`\nUptime: `%s`", m.CPULoad, m.Uptime)
	}

	snitchText := ""
	if d.config.CronitorPingURL != "" {
		snitchText = "\nSnitch: `Cronitor 🛰️`"
	}

	fields := []DiscordField{
		{
			Name:   cpuFieldName,
			Value:  cpuValue,
			Inline: true,
		},
		{
			Name:   "📊 RAM & Swap",
			Value:  fmt.Sprintf("RAM: `%.2f/%.2f GB` (%.1f%%)\nSwap: `%.1f%%`", m.MemUsedGB, m.MemTotalGB, m.MemPercent, m.SwapPercent),
			Inline: true,
		},
		{
			Name:   "📶 Network I/O",
			Value:  netText,
			Inline: true,
		},
		{
			Name:   "🔥 Top 5 RAM Consumers",
			Value:  procText,
			Inline: true,
		},
		{
			Name:   "🛡️ Host & Telemetry",
			Value:  fmt.Sprintf("Host: `%s`\nOS: `%s`\nKernel: `%s`\nCPU: `%s`\nSpecs: `%s`%s", d.config.HostName, m.OSInfo, m.Kernel, m.CPUModel, d.config.HostSpecs, snitchText),
			Inline: true,
		},
		{
			Name:   "💾 Physical Storage",
			Value:  diskText,
			Inline: false,
		},
	}

	return DiscordEmbed{
		Title:       fmt.Sprintf("🖥️ %s Status: %s", d.config.HostName, statusBadge),
		Description: fmt.Sprintf("**Pulse:** Updated %s • *If older than 1 min, host is OFFLINE/DOWN*", lastUpdateStr),
		Color:       color,
		Fields:      fields,
		Footer: DiscordFooter{
			Text: "Auto-refreshes every 30s • Sentinel Monitor Engine (Go)",
		},
		Timestamp: time.Now().UTC().Format(time.RFC3339),
	}
}

// UpdateStatusBoard updates an existing message via PATCH or creates a new one via POST.
func (d *DiscordClient) UpdateStatusBoard(m *SystemMetrics, currentMsgID string) (string, error) {
	embed := d.BuildStatusEmbed(m)
	payload := DiscordMessagePayload{
		Embeds: []DiscordEmbed{embed},
	}
	bodyBytes, err := json.Marshal(payload)
	if err != nil {
		return "", fmt.Errorf("failed to encode Discord payload: %w", err)
	}

	authVal := "Bot " + d.config.DiscordBotToken

	// 1. Try PATCH if existing message ID exists
	if currentMsgID != "" {
		patchURL := fmt.Sprintf(
			"https://discord.com/api/v10/channels/%s/messages/%s",
			d.config.StatusChannelID, currentMsgID,
		)
		req, err := http.NewRequest(http.MethodPatch, patchURL, bytes.NewReader(bodyBytes))
		if err == nil {
			req.Header.Set("Authorization", authVal)
			req.Header.Set("Content-Type", "application/json")

			resp, err := d.httpClient.Do(req)
			if err == nil {
				defer resp.Body.Close()
				if resp.StatusCode >= 200 && resp.StatusCode < 300 {
					return currentMsgID, nil
				}
				if resp.StatusCode == http.StatusNotFound {
					fmt.Printf("[WARN] Existing status message %s not found (deleted?). Creating a new one...\n", currentMsgID)
				} else {
					respBody, _ := io.ReadAll(resp.Body)
					return "", fmt.Errorf("PATCH status message failed with HTTP %d: %s", resp.StatusCode, string(respBody))
				}
			} else {
				return "", fmt.Errorf("network error while updating status message: %w", err)
			}
		}
	}

	// 2. POST new message if no message ID or PATCH gave 404
	postURL := fmt.Sprintf(
		"https://discord.com/api/v10/channels/%s/messages",
		d.config.StatusChannelID,
	)
	req, err := http.NewRequest(http.MethodPost, postURL, bytes.NewReader(bodyBytes))
	if err != nil {
		return "", fmt.Errorf("failed to create POST request: %w", err)
	}
	req.Header.Set("Authorization", authVal)
	req.Header.Set("Content-Type", "application/json")

	resp, err := d.httpClient.Do(req)
	if err != nil {
		return "", fmt.Errorf("network error while creating status message: %w", err)
	}
	defer resp.Body.Close()

	respBody, _ := io.ReadAll(resp.Body)
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return "", fmt.Errorf("POST status message failed with HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	var resData struct {
		ID string `json:"id"`
	}
	if err := json.Unmarshal(respBody, &resData); err != nil || resData.ID == "" {
		return "", fmt.Errorf("discord response missing message id: %s", string(respBody))
	}

	return resData.ID, nil
}

// SendAlert delivers critical warning embeds to the alert channel.
func (d *DiscordClient) SendAlert(metric, severity, value, customMsg string, topProcs []ProcMetric) error {
	color := 0xFEE75C
	if strings.EqualFold(severity, "critical") {
		color = 0xED4245
	}

	title := fmt.Sprintf("🚨 Alert: %s Threshold Exceeded (%s)", strings.ToUpper(metric), strings.ToUpper(severity))
	desc := customMsg
	if desc == "" {
		desc = "System metric has breached configured alert threshold."
	}

	fields := []DiscordField{
		{
			Name:   "Metric Value",
			Value:  fmt.Sprintf("`%s`", value),
			Inline: true,
		},
		{
			Name:   "Host",
			Value:  fmt.Sprintf("%s (%s)", d.config.HostName, d.config.HostSpecs),
			Inline: false,
		},
	}

	if len(topProcs) > 0 {
		var procLines []string
		for _, p := range topProcs {
			procLines = append(procLines, fmt.Sprintf("• `%s`: `%.0f MB`", p.Name, p.MemMB))
		}
		fields = append(fields, DiscordField{
			Name:   "Top RAM Consumers",
			Value:  strings.Join(procLines, "\n"),
			Inline: false,
		})
	}

	payload := DiscordMessagePayload{
		Content: "@everyone System Alert Triggered",
		Embeds: []DiscordEmbed{
			{
				Title:       title,
				Description: desc,
				Color:       color,
				Fields:      fields,
				Footer: DiscordFooter{
					Text: "Sentinel Monitor Engine (Go) • Alert Dispatcher",
				},
				Timestamp: time.Now().UTC().Format(time.RFC3339),
			},
		},
	}

	bodyBytes, err := json.Marshal(payload)
	if err != nil {
		return fmt.Errorf("failed to encode alert payload: %w", err)
	}

	postURL := fmt.Sprintf(
		"https://discord.com/api/v10/channels/%s/messages",
		d.config.AlertChannelID,
	)
	req, err := http.NewRequest(http.MethodPost, postURL, bytes.NewReader(bodyBytes))
	if err != nil {
		return fmt.Errorf("failed to create alert request: %w", err)
	}
	req.Header.Set("Authorization", "Bot "+d.config.DiscordBotToken)
	req.Header.Set("Content-Type", "application/json")

	resp, err := d.httpClient.Do(req)
	if err != nil {
		return fmt.Errorf("network error dispatching alert: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		body, _ := io.ReadAll(resp.Body)
		return fmt.Errorf("alert delivery failed (HTTP %d): %s", resp.StatusCode, string(body))
	}

	return nil
}
