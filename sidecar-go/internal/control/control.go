package control

import (
	"context"
	"encoding/json"
	"log"
	"net/http"
	"time"

	"serna-daemon/internal/proxy"
)

type StatusResponse struct {
	DPIEnabled          bool   `json:"dpi_enabled"`
	AdblockEnabled      bool   `json:"adblock_enabled"`
	BlockedDomainsCount int    `json:"blocked_domains_count"`
	DoHProvider         string `json:"doh_provider"`
	DPILearnedHosts     int    `json:"dpi_learned_hosts"`
}

// Start launches the local HTTP control API on addr (default 127.0.0.1:10809).
func Start(ctx context.Context, addr string, srv *proxy.Server) *http.Server {
	mux := http.NewServeMux()

	writeStatus := func(w http.ResponseWriter) {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(StatusResponse{
			DPIEnabled:          srv.DPIEnabled.Load(),
			AdblockEnabled:      srv.AdblockEnabled.Load(),
			BlockedDomainsCount: srv.Blocker.Count(),
			DoHProvider:         srv.Resolver.ActiveProvider(),
			DPILearnedHosts:     srv.DPIEngine.LearnedHostsCount(),
		})
	}

	withCORS := func(h http.HandlerFunc) http.HandlerFunc {
		return func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Access-Control-Allow-Origin", "*")
			w.Header().Set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
			w.Header().Set("Access-Control-Allow-Headers", "Content-Type")
			if r.Method == http.MethodOptions {
				w.WriteHeader(http.StatusNoContent)
				return
			}
			h(w, r)
		}
	}

	mux.HandleFunc("/status", withCORS(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodGet {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		writeStatus(w)
	}))

	mux.HandleFunc("/toggle-dpi", withCORS(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		val := srv.ToggleDPI()
		log.Printf("[control] DPI Shield toggled -> %v", val)
		writeStatus(w)
	}))

	mux.HandleFunc("/toggle-adblock", withCORS(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}
		val := srv.ToggleAdblock()
		log.Printf("[control] AdBlock toggled -> %v", val)
		writeStatus(w)
	}))

	httpSrv := &http.Server{
		Addr:              addr,
		Handler:           mux,
		ReadHeaderTimeout: 5 * time.Second,
	}

	go func() {
		log.Printf("[control] HTTP API listening on http://%s", addr)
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
