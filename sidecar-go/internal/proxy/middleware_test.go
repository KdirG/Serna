package proxy

import (
	"context"
	"io"
	"net"
	"sync/atomic"
	"testing"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/dpi"
)

func TestAdblockMiddlewareShortCircuitsBlockedDomain(t *testing.T) {
	var enabled atomic.Bool
	enabled.Store(true)
	blocker := adblock.New()

	clientSide, serverSide := net.Pipe()
	defer clientSide.Close()
	defer serverSide.Close()

	ctx := &ConnContext{
		Ctx:    context.Background(),
		Client: serverSide,
		Host:   "ads.doubleclick.net",
		Port:   443,
	}

	nextCalled := false
	mw := NewAdblockMiddleware(&enabled, blocker)

	done := make(chan []byte, 1)
	go func() {
		buf := make([]byte, 10)
		_, _ = io.ReadFull(clientSide, buf)
		done <- buf
	}()

	err := runMiddlewareChain(ctx, []ConnMiddleware{mw}, func(c *ConnContext) error {
		nextCalled = true
		return nil
	})
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if nextCalled {
		t.Fatal("expected blocked domain to short-circuit middleware chain")
	}

	reply := <-done
	if reply[0] != 0x05 || reply[1] != 0x02 {
		t.Fatalf("expected SOCKS5 0x02 ruleset rejection, got %x", reply[:2])
	}

	// Disabling adblock should let traffic pass through to terminal handler
	enabled.Store(false)
	ctx2 := &ConnContext{
		Ctx:    context.Background(),
		Client: serverSide,
		Host:   "ads.doubleclick.net",
		Port:   443,
	}
	if err := runMiddlewareChain(ctx2, []ConnMiddleware{mw}, func(c *ConnContext) error {
		nextCalled = true
		return nil
	}); err != nil {
		t.Fatalf("unexpected error when disabled: %v", err)
	}
	if !nextCalled {
		t.Fatal("expected terminal handler to run when adblock is disabled")
	}
}

func TestDPIShieldMiddlewareAttachesAdaptiveConnectOnlyOnHTTPS(t *testing.T) {
	var enabled atomic.Bool
	enabled.Store(true)
	engine := dpi.NewEngine()
	mw := NewDPIShieldMiddleware(&enabled, nil, engine)

	ctxHTTPS := &ConnContext{Ctx: context.Background(), Host: "example.com", Port: 443}
	_ = runMiddlewareChain(ctxHTTPS, []ConnMiddleware{mw}, func(c *ConnContext) error { return nil })
	if ctxHTTPS.CustomConnect == nil {
		t.Fatal("expected CustomConnect on port 443 when DPI is enabled")
	}

	ctxHTTP := &ConnContext{Ctx: context.Background(), Host: "example.com", Port: 80}
	_ = runMiddlewareChain(ctxHTTP, []ConnMiddleware{mw}, func(c *ConnContext) error { return nil })
	if ctxHTTP.CustomConnect != nil {
		t.Fatal("expected no CustomConnect on port 80")
	}

	ctxLocal := &ConnContext{Ctx: context.Background(), Host: "127.0.0.1", Port: 443}
	_ = runMiddlewareChain(ctxLocal, []ConnMiddleware{mw}, func(c *ConnContext) error { return nil })
	if ctxLocal.CustomConnect != nil {
		t.Fatal("expected no CustomConnect for localhost")
	}

	enabled.Store(false)
	ctxOff := &ConnContext{Ctx: context.Background(), Host: "example.com", Port: 443}
	_ = runMiddlewareChain(ctxOff, []ConnMiddleware{mw}, func(c *ConnContext) error { return nil })
	if ctxOff.CustomConnect != nil {
		t.Fatal("expected no CustomConnect when DPI is disabled")
	}
}

func TestMiddlewareChainRecoversFromPanic(t *testing.T) {
	clientSide, serverSide := net.Pipe()
	defer clientSide.Close()
	defer serverSide.Close()

	done := make(chan []byte, 1)
	go func() {
		buf := make([]byte, 10)
		_, _ = io.ReadFull(clientSide, buf)
		done <- buf
	}()

	ctx := &ConnContext{
		Ctx:    context.Background(),
		Client: serverSide,
		Host:   "panic.test",
		Port:   443,
	}

	panickingMW := func(c *ConnContext, next func() error) error {
		panic("boom")
	}

	_ = runMiddlewareChain(ctx, []ConnMiddleware{panickingMW}, func(c *ConnContext) error {
		return nil
	})

	reply := <-done
	if reply[0] != 0x05 || reply[1] != 0x01 {
		t.Fatalf("expected SOCKS5 0x01 general failure after panic recovery, got %x", reply[:2])
	}
}
