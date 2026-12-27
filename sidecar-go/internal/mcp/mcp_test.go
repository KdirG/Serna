package mcp

import (
	"bytes"
	"net/http"
	"net/http/httptest"
	"testing"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/proxy"
)

func TestMCPServerSecurityControls(t *testing.T) {
	proxySrv := proxy.NewServer("127.0.0.1:10808", adblock.New(), doh.New())
	const bridgeToken = "bridge-secret"
	const mcpToken = "mcp-secret-token"
	srv := NewServer("127.0.0.1:10810", "http://127.0.0.1:10811", bridgeToken, mcpToken, proxySrv)
	h := srv.Handler()

	togglePayload := []byte(`{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"toggle_adblock","arguments":{}}}`)

	// 1. Repro: evil.example Origin trying to call MCP toggle_adblock MUST get 403 and NO CORS header
	reqEvil := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10810/message", bytes.NewReader(togglePayload))
	reqEvil.Host = "127.0.0.1:10810"
	reqEvil.Header.Set("Origin", "https://evil.example")
	reqEvil.Header.Set("Authorization", "Bearer "+mcpToken)
	recEvil := httptest.NewRecorder()
	h.ServeHTTP(recEvil, reqEvil)
	if recEvil.Code != http.StatusForbidden {
		t.Fatalf("expected 403 for any browser Origin on MCP, got %d", recEvil.Code)
	}
	if recEvil.Header().Get("Access-Control-Allow-Origin") != "" {
		t.Fatalf("expected no CORS header on MCP, got %q", recEvil.Header().Get("Access-Control-Allow-Origin"))
	}
	if !proxySrv.AdblockEnabled.Load() {
		t.Fatal("adblock must not change when Origin is rejected")
	}

	// 2. Local process without token MUST get 401
	reqNoTok := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10810/message", bytes.NewReader(togglePayload))
	reqNoTok.Host = "127.0.0.1:10810"
	recNoTok := httptest.NewRecorder()
	h.ServeHTTP(recNoTok, reqNoTok)
	if recNoTok.Code != http.StatusUnauthorized {
		t.Fatalf("expected 401 without token, got %d", recNoTok.Code)
	}

	// 3. DNS rebinding Host header MUST get 403
	reqHost := httptest.NewRequest(http.MethodPost, "http://evil.example:10810/message", bytes.NewReader(togglePayload))
	reqHost.Host = "evil.example:10810"
	reqHost.Header.Set("Authorization", "Bearer "+mcpToken)
	recHost := httptest.NewRecorder()
	h.ServeHTTP(recHost, reqHost)
	if recHost.Code != http.StatusForbidden {
		t.Fatalf("expected 403 for non-local Host, got %d", recHost.Code)
	}

	// 4. Legitimate non-browser MCP client with Bearer token MUST succeed with no CORS *
	reqOK := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:10810/message", bytes.NewReader(togglePayload))
	reqOK.Host = "127.0.0.1:10810"
	reqOK.Header.Set("Authorization", "Bearer "+mcpToken)
	recOK := httptest.NewRecorder()
	h.ServeHTTP(recOK, reqOK)
	if recOK.Code != http.StatusOK {
		t.Fatalf("expected 200 for authenticated MCP call, got %d", recOK.Code)
	}
	if recOK.Header().Get("Access-Control-Allow-Origin") != "" {
		t.Fatalf("MCP must never send Access-Control-Allow-Origin, got %q", recOK.Header().Get("Access-Control-Allow-Origin"))
	}
	if proxySrv.AdblockEnabled.Load() {
		t.Fatal("expected adblock to toggle to false for authenticated MCP call")
	}
}
