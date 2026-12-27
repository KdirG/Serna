package sec

import (
	"crypto/rand"
	"crypto/subtle"
	"encoding/hex"
	"net/http"
	"strings"
)

// RandomToken returns a 32-byte cryptographically random hex token.
func RandomToken() string {
	b := make([]byte, 32)
	_, _ = rand.Read(b)
	return hex.EncodeToString(b)
}

// ConstantTimeEqual compares two tokens in constant time.
func ConstantTimeEqual(a, b string) bool {
	if len(a) == 0 || len(a) != len(b) {
		return false
	}
	return subtle.ConstantTimeCompare([]byte(a), []byte(b)) == 1
}

// ExtractToken reads the token from `X-Serna-Token` or `Authorization: Bearer <token>`.
func ExtractToken(r *http.Request) string {
	if tok := strings.TrimSpace(r.Header.Get("X-Serna-Token")); tok != "" {
		return tok
	}
	auth := strings.TrimSpace(r.Header.Get("Authorization"))
	if len(auth) > 7 && strings.EqualFold(auth[:7], "Bearer ") {
		return strings.TrimSpace(auth[7:])
	}
	return ""
}

// ValidLocalHost enforces strict Host header matching to prevent DNS rebinding attacks.
func ValidLocalHost(r *http.Request, expectedPort string) bool {
	h := strings.ToLower(strings.TrimSpace(r.Host))
	return h == "127.0.0.1:"+expectedPort || h == "localhost:"+expectedPort
}

// AllowedUIOrigin returns true only for trusted Tauri shell and local Vite dev origins.
func AllowedUIOrigin(origin string) bool {
	switch strings.ToLower(strings.TrimSpace(origin)) {
	case "http://tauri.localhost",
		"https://tauri.localhost",
		"tauri://localhost",
		"http://localhost:1420",
		"http://127.0.0.1:1420",
		"http://localhost:5173",
		"http://127.0.0.1:5173":
		return true
	default:
		return false
	}
}
