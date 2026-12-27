package main

import (
	"context"
	"log"
	"os"
	"os/signal"
	"syscall"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/control"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/mcp"
	"serna-daemon/internal/proxy"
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

	blocker := adblock.New()
	blocker.LoadOrRefreshExternalAsync()
	resolver := doh.New()

	proxySrv := proxy.NewServer(socks5Addr, blocker, resolver)
	control.Start(ctx, controlAPIAddr, proxySrv)

	bridgeToken := os.Getenv("SERNA_BRIDGE_TOKEN")
	mcpSrv := mcp.NewServer(mcpSSEAddr, tauriBridgeAddr, bridgeToken, proxySrv)
	mcpSrv.Start(ctx)

	if err := proxySrv.ListenAndServe(ctx); err != nil {
		log.Fatalf("[serna-daemon] socks5 server fatal error: %v", err)
	}
	log.Println("[serna-daemon] shutdown complete.")
}
