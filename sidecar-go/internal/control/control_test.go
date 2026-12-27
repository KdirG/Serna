package control

import (
	"net/http"
	"net/http/httptest"
	"testing"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/proxy"
)

func TestControlAPISecurityControls(t *testing.T) {
	srv := proxy.NewServer("127.0.0.1:10808", adblock.New(), doh.New())
	const token = "super-secret-session-token"
	h := NewHandler("127.0.0.1:10809", token, srv)

	// 1. Repro: evil.example Origin trying to toggle adblock MUST be 403 and MUST NOT change state or return CORS *
	req := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10809/toggle-adblock", nil)
	req.Host = "127.0.0.1:10809"
	req.Header.Set("Origin", "https://evil.example")
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, req)
	if rec.Code != http.StatusForbidden {
		t.Fatalf("expected 403 for evil Origin, got %d", rec.Code)
	}
	if rec.Header().Get("Access-Control-Allow-Origin") != "" {
		t.Fatalf("expected no CORS header for evil Origin, got %q", rec.Header().Get("Access-Control-Allow-Origin"))
	}
	if !srv.AdblockEnabled.Load() {
		t.Fatal("adblock state must not be changed by rejected evil Origin request")
	}

	// 2. Local process without token MUST get 401
	reqNoTok := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10809/toggle-adblock", nil)
	reqNoTok.Host = "127.0.0.1:10809"
	recNoTok := httptest.NewRecorder()
	h.ServeHTTP(recNoTok, reqNoTok)
	if recNoTok.Code != http.StatusUnauthorized {
		t.Fatalf("expected 401 without token, got %d", recNoTok.Code)
	}
	if !srv.AdblockEnabled.Load() {
		t.Fatal("adblock state must not be changed without token")
	}

	// 3. DNS rebinding Host header MUST get 403 even with valid token
	reqBadHost := httptest.NewRequest(http.MethodGet, "http://evil.example:10809/status", nil)
	reqBadHost.Host = "evil.example:10809"
	reqBadHost.Header.Set("X-Serna-Token", token)
	recBadHost := httptest.NewRecorder()
	h.ServeHTTP(recBadHost, reqBadHost)
	if recBadHost.Code != http.StatusForbidden {
		t.Fatalf("expected 403 for non-local Host, got %d", recBadHost.Code)
	}

	// 4. Legitimate Tauri UI Origin + valid token MUST succeed and echo exact Origin (never *)
	reqOK := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10809/toggle-adblock", nil)
	reqOK.Host = "127.0.0.1:10809"
	reqOK.Header.Set("Origin", "http://tauri.localhost")
	reqOK.Header.Set("X-Serna-Token", token)
	recOK := httptest.NewRecorder()
	h.ServeHTTP(recOK, reqOK)
	if recOK.Code != http.StatusOK {
		t.Fatalf("expected 200 for valid Tauri Origin + token, got %d", recOK.Code)
	}
	if got := recOK.Header().Get("Access-Control-Allow-Origin"); got != "http://tauri.localhost" {
		t.Fatalf("expected exact ACAO 'http://tauri.localhost', got %q", got)
	}
	if srv.AdblockEnabled.Load() {
		t.Fatal("expected adblock to toggle to false for authenticated request")
	}
}
