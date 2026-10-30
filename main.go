package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"
)

func logMsg(cfg *Config, msg string) {
	now := time.Now().Format("2006-01-02 15:04:05")
	entry := fmt.Sprintf("[%s] %s", now, msg)
	fmt.Println(entry)

	if cfg != nil {
		if f, err := os.OpenFile(cfg.LogFile(), os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0644); err == nil {
			_, _ = f.WriteString(entry + "\n")
			_ = f.Close()
		}
	}
}

func readExistingMessageID(statusFilePath string) string {
	data, err := os.ReadFile(statusFilePath)
	if err != nil {
		return ""
	}

	trimmed := strings.TrimSpace(string(data))
	if trimmed == "" {
		return ""
	}

	// Try reading structured JSON {"message_id": "..."}
	var structData struct {
		MessageID string `json:"message_id"`
	}
	if err := json.Unmarshal([]byte(trimmed), &structData); err == nil && structData.MessageID != "" {
		return structData.MessageID
	}

	// Try reading raw string json like "123456789"
	var rawStr string
	if err := json.Unmarshal([]byte(trimmed), &rawStr); err == nil && rawStr != "" {
		return rawStr
	}

	// Fallback to plain string if no json formatting
	return trimmed
}

func saveMessageID(statusFilePath, msgID string) error {
	payload := map[string]string{
		"message_id": msgID,
	}
	data, err := json.MarshalIndent(payload, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(statusFilePath, data, 0644)
}

func main() {
	onceFlag := flag.Bool("once", false, "Run telemetry collection and Discord sync once, then exit")
	flag.Parse()

	cfg, err := LoadConfig()
	if err != nil {
		fmt.Fprintf(os.Stderr, "[FATAL] Configuration error: %v\n", err)
		os.Exit(1)
	}

	logMsg(cfg, "=== Sentinel Monitor Engine Starting (Go) ===")
	logMsg(cfg, fmt.Sprintf("Sentinel initialized for host: %s (%s)", cfg.HostName, cfg.HostSpecs))

	discord := NewDiscordClient(cfg)
	collector := NewSystemCollector()
	alertChecker := NewAlertChecker(cfg)

	// Warm-up telemetry cycle
	_ = collector.Collect()
	time.Sleep(500 * time.Millisecond)

	currentMsgID := readExistingMessageID(cfg.StatusFile())
	if currentMsgID != "" {
		logMsg(cfg, fmt.Sprintf("Found existing status message ID: %s", currentMsgID))
	}

	// Handle graceful termination
	sigChan := make(chan os.Signal, 1)
	signal.Notify(sigChan, os.Interrupt, syscall.SIGINT, syscall.SIGTERM)

	runCycle := func() {
		metrics := collector.Collect()

		// 1. Update Discord Live Board
		newMsgID, err := discord.UpdateStatusBoard(metrics, currentMsgID)
		if err != nil {
			logMsg(cfg, fmt.Sprintf("[ERROR] Discord board update failed: %v", err))
		} else {
			if newMsgID != currentMsgID {
				currentMsgID = newMsgID
				if err := saveMessageID(cfg.StatusFile(), currentMsgID); err == nil {
					logMsg(cfg, fmt.Sprintf("Status message ID created/updated: %s", currentMsgID))
				}
			}
		}

		// 2. Alert Checks
		alertChecker.EvaluateAndNotify(discord, metrics)

		// 3. Cronitor Snitch Ping
		PingCronitor(cfg.CronitorPingURL)
	}

	// First immediate run
	runCycle()

	if *onceFlag {
		logMsg(cfg, "Single cycle complete (--once). Terminating.")
		return
	}

	logMsg(cfg, "Starting main polling loop (30s interval)...")
	ticker := time.NewTicker(30 * time.Second)
	defer ticker.Stop()

	for {
		select {
		case <-sigChan:
			logMsg(cfg, "Shutdown signal received. Stopping Sentinel...")
			return
		case <-ticker.C:
			runCycle()
		}
	}
}
