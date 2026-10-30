package main

import (
	"fmt"
	"net/http"
	"strings"
	"time"
)

var cronitorClient = &http.Client{
	Timeout: 5 * time.Second,
}

// PingCronitor sends a lightweight heartbeat ping to Cronitor dead man's snitch if configured.
func PingCronitor(pingURL string) {
	url := strings.TrimSpace(pingURL)
	if url == "" {
		return
	}

	req, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		fmt.Printf("[WARN] Invalid Cronitor ping URL: %v\n", err)
		return
	}
	req.Header.Set("User-Agent", "SentinelHeartbeatGo/1.0")

	resp, err := cronitorClient.Do(req)
	if err != nil {
		fmt.Printf("[WARN] Cronitor heartbeat ping failed: %v\n", err)
		return
	}
	_ = resp.Body.Close()
}
