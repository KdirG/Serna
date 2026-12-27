package mcp

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"sync"
	"time"

	"serna-daemon/internal/proxy"
	"serna-daemon/internal/sec"
)

type jsonRPCRequest struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id,omitempty"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params,omitempty"`
}

type jsonRPCResponse struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id,omitempty"`
	Result  any             `json:"result,omitempty"`
	Error   *rpcError       `json:"error,omitempty"`
}

type rpcError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

type session struct {
	id   string
	send chan []byte
}

// Server exposes a token-authenticated Model Context Protocol (MCP) SSE server on 127.0.0.1:10810.
type Server struct {
	addr        string
	port        string
	tauriBridge string
	bridgeToken string
	mcpToken    string
	proxySrv    *proxy.Server
	httpClient  *http.Client
	mu          sync.RWMutex
	sessions    map[string]*session
}

func NewServer(addr, tauriBridge, bridgeToken, mcpToken string, proxySrv *proxy.Server) *Server {
	_, port, err := net.SplitHostPort(addr)
	if err != nil || port == "" {
		port = "10810"
	}
	return &Server{
		addr:        addr,
		port:        port,
		tauriBridge: tauriBridge,
		bridgeToken: bridgeToken,
		mcpToken:    mcpToken,
		proxySrv:    proxySrv,
		httpClient:  &http.Client{Timeout: 10 * time.Second},
		sessions:    make(map[string]*session),
	}
}

// Handler returns the hardened HTTP handler for the MCP server (exported for testing).
// Enforces strict Host check, rejects ANY browser Origin header (no CORS *), and requires mcpToken.
func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/sse", s.guard(s.handleSSE))
	mux.HandleFunc("/message", s.guard(s.handleMessage))
	return mux
}

func (s *Server) guard(next http.HandlerFunc) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if !sec.ValidLocalHost(r, s.port) {
			http.Error(w, "forbidden host", http.StatusForbidden)
			return
		}
		// Browser pages must never access the MCP server directly.
		if strings.TrimSpace(r.Header.Get("Origin")) != "" {
			http.Error(w, "forbidden origin", http.StatusForbidden)
			return
		}
		if !sec.ConstantTimeEqual(sec.ExtractToken(r), s.mcpToken) {
			http.Error(w, "unauthorized", http.StatusUnauthorized)
			return
		}
		next(w, r)
	}
}

func (s *Server) Start(ctx context.Context) *http.Server {
	httpSrv := &http.Server{
		Addr:              s.addr,
		Handler:           s.Handler(),
		ReadHeaderTimeout: 10 * time.Second,
	}

	go func() {
		log.Printf("[mcp] authenticated SSE server listening on http://%s/sse", s.addr)
		if err := httpSrv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			log.Printf("[mcp] server error: %v", err)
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

func (s *Server) handleSSE(w http.ResponseWriter, r *http.Request) {
	flusher, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "streaming unsupported", http.StatusInternalServerError)
		return
	}

	w.Header().Set("Content-Type", "text/event-stream")
	w.Header().Set("Cache-Control", "no-cache")
	w.Header().Set("Connection", "keep-alive")

	sid := newSessionID()
	sess := &session{
		id:   sid,
		send: make(chan []byte, 32),
	}

	s.mu.Lock()
	s.sessions[sid] = sess
	s.mu.Unlock()

	defer func() {
		s.mu.Lock()
		delete(s.sessions, sid)
		s.mu.Unlock()
	}()

	// Notify MCP client of the POST message endpoint
	fmt.Fprintf(w, "event: endpoint\ndata: /message?sessionId=%s\n\n", sid)
	flusher.Flush()

	ticker := time.NewTicker(25 * time.Second)
	defer ticker.Stop()

	for {
		select {
		case <-r.Context().Done():
			return
		case msg := <-sess.send:
			fmt.Fprintf(w, "event: message\ndata: %s\n\n", msg)
			flusher.Flush()
		case <-ticker.C:
			fmt.Fprintf(w, ": keepalive\n\n")
			flusher.Flush()
		}
	}
}

func (s *Server) handleMessage(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	sid := r.URL.Query().Get("sessionId")
	s.mu.RLock()
	sess := s.sessions[sid]
	s.mu.RUnlock()

	var req jsonRPCRequest
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "invalid json-rpc payload", http.StatusBadRequest)
		return
	}

	// Notifications have no ID and expect no JSON-RPC response
	if len(req.ID) == 0 || string(req.ID) == "null" {
		w.WriteHeader(http.StatusAccepted)
		return
	}

	resp := s.dispatch(req)
	payload, _ := json.Marshal(resp)

	if sess != nil {
		select {
		case sess.send <- payload:
		default:
		}
		w.WriteHeader(http.StatusAccepted)
		return
	}

	// Also support direct HTTP JSON-RPC response when no SSE sessionId is attached
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write(payload)
}

func (s *Server) dispatch(req jsonRPCRequest) jsonRPCResponse {
	switch req.Method {
	case "initialize":
		return jsonRPCResponse{
			JSONRPC: "2.0",
			ID:      req.ID,
			Result: map[string]any{
				"protocolVersion": "2024-11-05",
				"capabilities": map[string]any{
					"tools": map[string]any{},
				},
				"serverInfo": map[string]any{
					"name":    "serna-browser",
					"version": "0.1.0",
				},
			},
		}

	case "tools/list":
		return jsonRPCResponse{
			JSONRPC: "2.0",
			ID:      req.ID,
			Result: map[string]any{
				"tools": toolDefinitions(),
			},
		}

	case "tools/call":
		var params struct {
			Name      string         `json:"name"`
			Arguments map[string]any `json:"arguments"`
		}
		if err := json.Unmarshal(req.Params, &params); err != nil {
			return jsonRPCResponse{
				JSONRPC: "2.0",
				ID:      req.ID,
				Error:   &rpcError{Code: -32602, Message: "invalid tool call params"},
			}
		}
		text, isErr := s.callTool(params.Name, params.Arguments)
		return jsonRPCResponse{
			JSONRPC: "2.0",
			ID:      req.ID,
			Result: map[string]any{
				"content": []map[string]any{
					{"type": "text", "text": text},
				},
				"isError": isErr,
			},
		}

	default:
		return jsonRPCResponse{
			JSONRPC: "2.0",
			ID:      req.ID,
			Error:   &rpcError{Code: -32601, Message: "method not found: " + req.Method},
		}
	}
}

func (s *Server) callTool(name string, args map[string]any) (string, bool) {
	switch name {
	case "toggle_dpi":
		enabled := s.proxySrv.ToggleDPI()
		out, _ := json.Marshal(map[string]any{
			"dpi_enabled":     enabled,
			"adblock_enabled": s.proxySrv.AdblockEnabled.Load(),
		})
		return string(out), false

	case "toggle_adblock":
		enabled := s.proxySrv.ToggleAdblock()
		out, _ := json.Marshal(map[string]any{
			"dpi_enabled":     s.proxySrv.DPIEnabled.Load(),
			"adblock_enabled": enabled,
		})
		return string(out), false

	case "list_tabs":
		return s.forwardToTauri(http.MethodGet, "/tabs", nil)

	case "get_active_tab_content":
		return s.forwardToTauri(http.MethodGet, "/tabs/active/content", nil)

	case "open_tab":
		return s.forwardToTauri(http.MethodPost, "/tabs/open", args)

	case "navigate":
		return s.forwardToTauri(http.MethodPost, "/tabs/navigate", args)

	case "search_history":
		q, _ := args["query"].(string)
		limit := 10
		if lf, ok := args["limit"].(float64); ok && lf > 0 {
			limit = int(lf)
		}
		path := fmt.Sprintf("/history/search?q=%s&limit=%s", url.QueryEscape(q), strconv.Itoa(limit))
		return s.forwardToTauri(http.MethodGet, path, nil)

	default:
		return "unknown tool: " + name, true
	}
}

func (s *Server) forwardToTauri(method, path string, body any) (string, bool) {
	var reader io.Reader
	if body != nil {
		b, _ := json.Marshal(body)
		reader = bytes.NewReader(b)
	}
	req, err := http.NewRequest(method, s.tauriBridge+path, reader)
	if err != nil {
		return err.Error(), true
	}
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if s.bridgeToken != "" {
		req.Header.Set("X-Serna-Token", s.bridgeToken)
	}

	resp, err := s.httpClient.Do(req)
	if err != nil {
		return fmt.Sprintf("Tauri browser bridge unavailable (%s): %v", s.tauriBridge, err), true
	}
	defer resp.Body.Close()

	data, err := io.ReadAll(io.LimitReader(resp.Body, 2*1024*1024))
	if err != nil {
		return err.Error(), true
	}
	return string(data), resp.StatusCode >= 400
}

func toolDefinitions() []map[string]any {
	return []map[string]any{
		{
			"name":        "list_tabs",
			"description": "List all open browser tabs in Serna Browser with id, title, url, active, and sleeping state.",
			"inputSchema": map[string]any{"type": "object", "properties": map[string]any{}},
		},
		{
			"name":        "get_active_tab_content",
			"description": "Get metadata and active page URL/title/content snapshot of the currently active browser tab.",
			"inputSchema": map[string]any{"type": "object", "properties": map[string]any{}},
		},
		{
			"name":        "open_tab",
			"description": "Open a new internal browser tab at the given URL.",
			"inputSchema": map[string]any{
				"type": "object",
				"properties": map[string]any{
					"url": map[string]any{"type": "string", "description": "URL to open in the new tab"},
				},
				"required": []string{"url"},
			},
		},
		{
			"name":        "navigate",
			"description": "Navigate the active tab (or a specific tab_id) to a new URL.",
			"inputSchema": map[string]any{
				"type": "object",
				"properties": map[string]any{
					"url":    map[string]any{"type": "string", "description": "Destination URL"},
					"tab_id": map[string]any{"type": "string", "description": "Optional tab ID (defaults to active tab)"},
				},
				"required": []string{"url"},
			},
		},
		{
			"name":        "toggle_dpi",
			"description": "Toggle the zero-restart DPI Shield (DoH + TLS ClientHello SNI fragmentation).",
			"inputSchema": map[string]any{"type": "object", "properties": map[string]any{}},
		},
		{
			"name":        "toggle_adblock",
			"description": "Toggle the network-level SOCKS5 AdBlocker sinkhole.",
			"inputSchema": map[string]any{"type": "object", "properties": map[string]any{}},
		},
		{
			"name":        "search_history",
			"description": "Search the user's opt-in encrypted local full-text browsing history (SQLite FTS5). Requires both history indexing and MCP history access to be enabled by the user.",
			"inputSchema": map[string]any{
				"type": "object",
				"properties": map[string]any{
					"query": map[string]any{"type": "string", "description": "Full-text search query (leave empty for recent pages)"},
					"limit": map[string]any{"type": "integer", "description": "Maximum number of results (default 10)"},
				},
				"required": []string{"query"},
			},
		},
	}
}

func newSessionID() string {
	b := make([]byte, 12)
	_, _ = rand.Read(b)
	return hex.EncodeToString(b)
}
