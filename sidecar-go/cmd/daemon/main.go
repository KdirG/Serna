package main

import (
	"context"
	"log"
	"os"
	"os/signal"
	"strings"
	"syscall"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/control"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/mcp"
	"serna-daemon/internal/proxy"
	"serna-daemon/internal/sec"
)

const (
	socks5Addr      = "127.0.0.1:10808"
	controlAPIAddr  = "127.0.0.1:10809"
	mcpSSEAddr      = "127.0.0.1:10810"
	tauriBridgeAddr = "http://127.0.0.1:10811"
)

func main() {
	log.SetFlags(log.LstdFlags | log.Lmicroseconds)
	log.Println("[serna-daemon] starting Serna Browser network & MCP daemon...")

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	// Never run unauthenticated: fall back to CSPRNG tokens if launched standalone.
	bridgeToken := strings.TrimSpace(os.Getenv("SERNA_BRIDGE_TOKEN"))
	if bridgeToken == "" {
		bridgeToken = sec.RandomToken()
		log.Println("[serna-daemon] SERNA_BRIDGE_TOKEN not set; generated ephemeral control/bridge token")
	}
	mcpToken := strings.TrimSpace(os.Getenv("SERNA_MCP_TOKEN"))
	if mcpToken == "" {
		mcpToken = sec.RandomToken()
		log.Println("[serna-daemon] SERNA_MCP_TOKEN not set; generated ephemeral MCP token")
	}

	blocker := adblock.New()
	blocker.StartPeriodicRefresh(ctx)
	resolver := doh.New()

	proxySrv := proxy.NewServer(socks5Addr, blocker, resolver)
	control.Start(ctx, controlAPIAddr, bridgeToken, proxySrv)

	mcpSrv := mcp.NewServer(mcpSSEAddr, tauriBridgeAddr, bridgeToken, mcpToken, proxySrv)
	mcpSrv.Start(ctx)

	if err := proxySrv.ListenAndServe(ctx); err != nil {
		log.Fatalf("[serna-daemon] socks5 server fatal error: %v", err)
	}
	log.Println("[serna-daemon] shutdown complete.")
}
