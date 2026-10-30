package main

import (
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"

	"github.com/joho/godotenv"
)

// Config holds all configuration values for Sentinel Monitor.
type Config struct {
	BaseDir             string
	DiscordBotToken     string
	StatusChannelID     string
	AlertChannelID      string
	CronitorPingURL     string
	AlertCooldownSecs   int64
	HostName            string
	HostSpecs           string
}

// LoadConfig discovers the base directory, loads .env if present, and parses config variables.
func LoadConfig() (*Config, error) {
	// Determine base directory from executable path, fallback to working directory
	baseDir := "."
	if exePath, err := os.Executable(); err == nil {
		exeDir := filepath.Dir(exePath)
		// If running from go build cache or temp, check if current directory has .env
		if _, err := os.Stat(filepath.Join(exeDir, ".env")); err == nil {
			baseDir = exeDir
		} else if cwd, err := os.Getwd(); err == nil {
			baseDir = cwd
		} else {
			baseDir = exeDir
		}
	} else if cwd, err := os.Getwd(); err == nil {
		baseDir = cwd
	}

	// Attempt to load .env file
	envFile := filepath.Join(baseDir, ".env")
	if _, err := os.Stat(envFile); err == nil {
		_ = godotenv.Load(envFile)
	} else {
		_ = godotenv.Load()
	}

	token := strings.TrimSpace(os.Getenv("DISCORD_BOT_TOKEN"))
	if token == "" {
		return nil, errors.New("missing DISCORD_BOT_TOKEN in environment or .env")
	}

	statusChannel := strings.TrimSpace(os.Getenv("DISCORD_STATUS_CHANNEL_ID"))
	if statusChannel == "" {
		statusChannel = strings.TrimSpace(os.Getenv("DISCORD_CHANNEL_ID"))
	}
	if statusChannel == "" {
		return nil, errors.New("missing DISCORD_STATUS_CHANNEL_ID or DISCORD_CHANNEL_ID in environment or .env")
	}

	alertChannel := strings.TrimSpace(os.Getenv("DISCORD_ALERT_CHANNEL_ID"))
	if alertChannel == "" {
		alertChannel = strings.TrimSpace(os.Getenv("DISCORD_CHANNEL_ID"))
	}
	if alertChannel == "" {
		alertChannel = statusChannel
	}

	cronitorPingURL := strings.TrimSpace(os.Getenv("CRONITOR_PING_URL"))

	cooldownSecs := int64(300)
	if cdStr := strings.TrimSpace(os.Getenv("ALERT_COOLDOWN_SECONDS")); cdStr != "" {
		if val, err := strconv.ParseInt(cdStr, 10, 64); err == nil && val > 0 {
			cooldownSecs = val
		}
	}

	defaultHost := "Acer Debian 13"
	defaultSpecs := "Docker & Hermes Node"
	if runtime.GOOS == "windows" {
		defaultHost = "Win 11 Lite"
		defaultSpecs = "Ryzen 7 8700G"
	}

	hostName := strings.TrimSpace(os.Getenv("SENTINEL_HOST_NAME"))
	if hostName == "" {
		if h, err := os.Hostname(); err == nil && h != "" {
			hostName = defaultHost
		} else {
			hostName = defaultHost
		}
	}

	hostSpecs := strings.TrimSpace(os.Getenv("SENTINEL_HOST_SPECS"))
	if hostSpecs == "" {
		hostSpecs = defaultSpecs
	}

	return &Config{
		BaseDir:           baseDir,
		DiscordBotToken:   token,
		StatusChannelID:   statusChannel,
		AlertChannelID:    alertChannel,
		CronitorPingURL:   cronitorPingURL,
		AlertCooldownSecs: cooldownSecs,
		HostName:          hostName,
		HostSpecs:         hostSpecs,
	}, nil
}

// StatusFile returns the path to the status message ID store.
func (c *Config) StatusFile() string {
	return filepath.Join(c.BaseDir, ".status_message_id.json")
}

// AlertStateFile returns the path to the alert state cooldown store.
func (c *Config) AlertStateFile() string {
	return filepath.Join(c.BaseDir, ".alert_state.json")
}

// LogFile returns the path to the output log file.
func (c *Config) LogFile() string {
	return filepath.Join(c.BaseDir, "sentinel.log")
}
