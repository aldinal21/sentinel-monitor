package main

import (
	"encoding/json"
	"fmt"
	"os"
	"sync"
	"time"
)

// AlertState manages alert timestamps to implement cooldowns.
type AlertState struct {
	mu       sync.Mutex
	LastSent map[string]int64 `json:"last_sent"`
}

// LoadAlertState reads existing alert cooldowns from disk.
func LoadAlertState(filePath string) *AlertState {
	state := &AlertState{
		LastSent: make(map[string]int64),
	}

	data, err := os.ReadFile(filePath)
	if err == nil {
		// Attempt parsing as direct map or wrapped struct
		var rawMap map[string]int64
		if err := json.Unmarshal(data, &rawMap); err == nil {
			state.LastSent = rawMap
		} else {
			var wrapped struct {
				LastSent map[string]int64 `json:"last_sent"`
			}
			if err := json.Unmarshal(data, &wrapped); err == nil && wrapped.LastSent != nil {
				state.LastSent = wrapped.LastSent
			}
		}
	}
	return state
}

// CanSend evaluates whether the cooldown has elapsed for the given metric.
func (s *AlertState) CanSend(metric string, cooldownSecs int64) bool {
	s.mu.Lock()
	defer s.mu.Unlock()

	now := time.Now().Unix()
	if last, exists := s.LastSent[metric]; exists {
		if now-last < cooldownSecs {
			return false
		}
	}
	return true
}

// RecordSent records the current timestamp and persists to disk.
func (s *AlertState) RecordSent(filePath string, metric string) {
	s.mu.Lock()
	defer s.mu.Unlock()

	s.LastSent[metric] = time.Now().Unix()
	if data, err := json.MarshalIndent(s.LastSent, "", "  "); err == nil {
		_ = os.WriteFile(filePath, data, 0644)
	}
}

// AlertChecker evaluates alert thresholds and triggers notifications.
type AlertChecker struct {
	config *Config
	state  *AlertState
}

// NewAlertChecker initializes an AlertChecker with persisted state.
func NewAlertChecker(cfg *Config) *AlertChecker {
	return &AlertChecker{
		config: cfg,
		state:  LoadAlertState(cfg.AlertStateFile()),
	}
}

// EvaluateAndNotify checks system thresholds and sends Discord alerts when breached.
func (a *AlertChecker) EvaluateAndNotify(discord *DiscordClient, m *SystemMetrics) {
	cooldown := a.config.AlertCooldownSecs

	// 1. CPU Threshold Check
	if m.CPULoad >= 90.0 {
		metricKey := "cpu"
		if a.state.CanSend(metricKey, cooldown) {
			valStr := fmt.Sprintf("%.1f%%", m.CPULoad)
			msg := fmt.Sprintf("CPU usage is critically high: %s", valStr)
			if err := discord.SendAlert(metricKey, "critical", valStr, msg, m.TopProcs); err == nil {
				a.state.RecordSent(a.config.AlertStateFile(), metricKey)
				fmt.Printf("[ALERT] Dispatched critical CPU alert (%s)\n", valStr)
			} else {
				fmt.Printf("[ERROR] Failed to send CPU alert: %v\n", err)
			}
		}
	}

	// 2. RAM Threshold Check
	if m.MemPercent >= 90.0 {
		metricKey := "memory"
		if a.state.CanSend(metricKey, cooldown) {
			valStr := fmt.Sprintf("%.1f%% (%.1f/%.1f GB)", m.MemPercent, m.MemUsedGB, m.MemTotalGB)
			msg := fmt.Sprintf("Physical memory exhaustion risk: %s", valStr)
			if err := discord.SendAlert(metricKey, "critical", valStr, msg, m.TopProcs); err == nil {
				a.state.RecordSent(a.config.AlertStateFile(), metricKey)
				fmt.Printf("[ALERT] Dispatched critical Memory alert (%s)\n", valStr)
			} else {
				fmt.Printf("[ERROR] Failed to send Memory alert: %v\n", err)
			}
		}
	}

	// 3. Primary Storage Check
	for _, disk := range m.Disks {
		if disk.IsRoot && disk.Percent >= 90.0 {
			metricKey := "storage"
			if a.state.CanSend(metricKey, cooldown) {
				valStr := fmt.Sprintf("%.1f%% (%d/%d GB)", disk.Percent, disk.UsedGB, disk.TotalGB)
				msg := fmt.Sprintf("Primary storage capacity critical on %s: %s", disk.Label, valStr)
				if err := discord.SendAlert(metricKey, "critical", valStr, msg, nil); err == nil {
					a.state.RecordSent(a.config.AlertStateFile(), metricKey)
					fmt.Printf("[ALERT] Dispatched critical Storage alert (%s)\n", valStr)
				} else {
					fmt.Printf("[ERROR] Failed to send Storage alert: %v\n", err)
				}
			}
		}
	}
}
