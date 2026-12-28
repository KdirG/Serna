package control

import (
	"context"
	"encoding/json"
	"log"
	"net"
	"net/http"
	"strings"
	"time"

	"serna-daemon/internal/proxy"
	"serna-daemon/internal/sec"
)

type StatusResponse struct {
	DPIEnabled          bool     `json:"dpi_enabled"`
	AdblockEnabled      bool     `json:"adblock_enabled"`
	BlockedDomainsCount int      `json:"blocked_domains_count"`
	AllowedDomains      []string `json:"allowed_domains"`
	DoHProvider         string   `json:"doh_provider"`
	DPILearnedHosts     int      `json:"dpi_learned_hosts"`
}

type domainReq struct {
	Domain string `json:"domain"`
}

// NewHandler constructs the hardened HTTP handler for the local control API.
// Enforces:
// 1) Strict Host header validation (anti-DNS-rebinding)
// 2) Strict Origin allowlist (rejects arbitrary web origins like https://evil.example; never emits CORS *)
// 3) Mandatory session token via X-Serna-Token or Authorization: Bearer
func NewHandler(addr string, apiToken string, srv *proxy.Server) http.Handler {
	_, port, err := net.SplitHostPort(addr)
	if err != nil || port == "" {
		port = "10809"
	}

	mux := http.NewServeMux()

	writeStatus := func(w http.ResponseWriter) {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(StatusResponse{
			DPIEnabled:          srv.DPIEnabled.Load(),
			AdblockEnabled:      srv.AdblockEnabled.Load(),
			BlockedDomainsCount: srv.Blocker.Count(),
			AllowedDomains:      srv.Blocker.AllowedDomains(),
			DoHProvider:         srv.Resolver.ActiveProvider(),
			DPILearnedHosts:     srv.DPIEngine.LearnedHostsCount(),
		})
	}

	guard := func(h http.HandlerFunc) http.HandlerFunc {
		return func(w http.ResponseWriter, r *http.Request) {
			if !sec.ValidLocalHost(r, port) {
				http.Error(w, "forbidden host", http.StatusForbidden)
				return
			}

			origin := strings.TrimSpace(r.Header.Get("Origin"))
			if origin != "" {
				if !sec.AllowedUIOrigin(origin) {
					http.Error(w, "forbidden origin", http.StatusForbidden)
					return
				}
				w.Header().Set("Access-Control-Allow-Origin", origin)
				w.Header().Set("Vary", "Origin")
				w.Header().Set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
				w.Header().Set("Access-Control-Allow-Headers", "Content-Type, X-Serna-Token, Authorization")
				w.Header().Set("Access-Control-Allow-Private-Network", "true")
			}

			if r.Method == http.MethodOptions {
				w.WriteHeader(http.StatusNoContent)
				return
			}

			if !sec.ConstantTimeEqual(sec.ExtractToken(r), apiToken) {
				http.Error(w, "unauthorized", http.StatusUnauthorized)
				return
			}

			h(w, r)
		}
	}

	mux.HandleFunc("/status", guard(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodGet {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		writeStatus(w)
	}))

	mux.HandleFunc("/toggle-dpi", guard(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		val := srv.ToggleDPI()
		log.Printf("[control] DPI Shield toggled -> %v", val)
		writeStatus(w)
	}))

	mux.HandleFunc("/toggle-adblock", guard(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		val := srv.ToggleAdblock()
		log.Printf("[control] AdBlock toggled -> %v", val)
		writeStatus(w)
	}))

	mux.HandleFunc("/adblock/allow", guard(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		var req domainReq
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil || strings.TrimSpace(req.Domain) == "" {
			http.Error(w, "invalid domain", http.StatusBadRequest)
			return
		}
		srv.Blocker.AllowDomain(req.Domain)
		log.Printf("[control] AdBlock allowlisted domain: %s", req.Domain)
		writeStatus(w)
	}))

	mux.HandleFunc("/adblock/unallow", guard(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		var req domainReq
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil || strings.TrimSpace(req.Domain) == "" {
			http.Error(w, "invalid domain", http.StatusBadRequest)
			return
		}
		srv.Blocker.RemoveAllowedDomain(req.Domain)
		log.Printf("[control] AdBlock removed allowlisted domain: %s", req.Domain)
		writeStatus(w)
	}))

	return mux
}

// Start launches the hardened local HTTP control API on addr (default 127.0.0.1:10809).
func Start(ctx context.Context, addr string, apiToken string, srv *proxy.Server) *http.Server {
	httpSrv := &http.Server{
		Addr:              addr,
		Handler:           NewHandler(addr, apiToken, srv),
		ReadHeaderTimeout: 5 * time.Second,
	}

	go func() {
		log.Printf("[control] authenticated HTTP API listening on http://%s", addr)
		if err := httpSrv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			log.Printf("[control] server error: %v", err)
		}
	}()

	go func() {
		<-ctx.Done()
		shutCtx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
		defer cancel()
		_ = httpSrv.Shutdown(shutCtx)
	}()

	return httpSrv
}
