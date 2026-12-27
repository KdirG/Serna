package proxy

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"sync"
	"sync/atomic"
	"time"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/dpi"
)

// Server implements a thread-safe SOCKS5 proxy backed by a pluggable middleware pipeline:
// 1) AdBlock Sinkhole middleware
// 2) Multi-DoH (RFC 8484, Fail-Closed) + Adaptive DPI middleware
// 3) Terminal dialer & full-duplex relay
type Server struct {
	Addr           string
	DPIEnabled     atomic.Bool
	AdblockEnabled atomic.Bool
	Blocker        *adblock.Blocker
	Resolver       *doh.Resolver
	DPIEngine      *dpi.Engine

	mwMu        sync.RWMutex
	middlewares []ConnMiddleware
}

func NewServer(addr string, blocker *adblock.Blocker, resolver *doh.Resolver) *Server {
	s := &Server{
		Addr:      addr,
		Blocker:   blocker,
		Resolver:  resolver,
		DPIEngine: dpi.NewEngine(),
	}
	s.DPIEnabled.Store(false)
	s.AdblockEnabled.Store(true)

	s.middlewares = []ConnMiddleware{
		NewAdblockMiddleware(&s.AdblockEnabled, blocker),
		NewDPIShieldMiddleware(&s.DPIEnabled, resolver, s.DPIEngine),
	}
	return s
}

// Use appends a pluggable ConnMiddleware to the proxy pipeline.
func (s *Server) Use(mw ConnMiddleware) {
	if mw == nil {
		return
	}
	s.mwMu.Lock()
	s.middlewares = append(s.middlewares, mw)
	s.mwMu.Unlock()
}

func (s *Server) snapshotMiddlewares() []ConnMiddleware {
	s.mwMu.RLock()
	defer s.mwMu.RUnlock()
	out := make([]ConnMiddleware, len(s.middlewares))
	copy(out, s.middlewares)
	return out
}

func (s *Server) ToggleDPI() bool {
	for {
		cur := s.DPIEnabled.Load()
		if s.DPIEnabled.CompareAndSwap(cur, !cur) {
			return !cur
		}
	}
}

func (s *Server) ToggleAdblock() bool {
	for {
		cur := s.AdblockEnabled.Load()
		if s.AdblockEnabled.CompareAndSwap(cur, !cur) {
			return !cur
		}
	}
}

func (s *Server) ListenAndServe(ctx context.Context) error {
	ln, err := net.Listen("tcp", s.Addr)
	if err != nil {
		return err
	}
	go func() {
		<-ctx.Done()
		_ = ln.Close()
	}()

	log.Printf("[socks5] listening on %s (dpi=%v, adblock=%v)", s.Addr, s.DPIEnabled.Load(), s.AdblockEnabled.Load())
	for {
		conn, err := ln.Accept()
		if err != nil {
			if ctx.Err() != nil || errors.Is(err, net.ErrClosed) {
				return nil
			}
			continue
		}
		go s.handleConn(ctx, conn)
	}
}

func (s *Server) handleConn(ctx context.Context, client net.Conn) {
	defer func() {
		if r := recover(); r != nil {
			log.Printf("[socks5] recovered panic in connection handler: %v", r)
		}
		_ = client.Close()
	}()

	if tcpConn, ok := client.(*net.TCPConn); ok {
		_ = tcpConn.SetNoDelay(true)
	}

	// 1. SOCKS5 Greeting: [VER, NMETHODS, METHODS...]
	header := make([]byte, 2)
	if _, err := io.ReadFull(client, header); err != nil {
		return
	}
	if header[0] != 0x05 {
		return
	}
	nMethods := int(header[1])
	methods := make([]byte, nMethods)
	if _, err := io.ReadFull(client, methods); err != nil {
		return
	}
	// Reply: SOCKS5, No Auth Required (0x00)
	if _, err := client.Write([]byte{0x05, 0x00}); err != nil {
		return
	}

	// 2. SOCKS5 Request: [VER, CMD, RSV, ATYP, DST.ADDR, DST.PORT]
	req := make([]byte, 4)
	if _, err := io.ReadFull(client, req); err != nil {
		return
	}
	if req[0] != 0x05 || req[1] != 0x01 {
		// Only CONNECT (0x01) is supported
		_, _ = client.Write([]byte{0x05, 0x07, 0x00, 0x01, 0, 0, 0, 0, 0, 0})
		return
	}

	var host string
	switch req[3] {
	case 0x01: // IPv4
		buf := make([]byte, 4)
		if _, err := io.ReadFull(client, buf); err != nil {
			return
		}
		host = net.IP(buf).String()
	case 0x03: // Domain name
		lenBuf := make([]byte, 1)
		if _, err := io.ReadFull(client, lenBuf); err != nil {
			return
		}
		domBuf := make([]byte, int(lenBuf[0]))
		if _, err := io.ReadFull(client, domBuf); err != nil {
			return
		}
		host = string(domBuf)
	case 0x04: // IPv6
		buf := make([]byte, 16)
		if _, err := io.ReadFull(client, buf); err != nil {
			return
		}
		host = net.IP(buf).String()
	default:
		_, _ = client.Write([]byte{0x05, 0x08, 0x00, 0x01, 0, 0, 0, 0, 0, 0})
		return
	}

	portBuf := make([]byte, 2)
	if _, err := io.ReadFull(client, portBuf); err != nil {
		return
	}
	port := int(binary.BigEndian.Uint16(portBuf))

	cc := &ConnContext{
		Ctx:    ctx,
		Client: client,
		Host:   host,
		Port:   port,
		Values: make(map[string]any),
	}

	_ = runMiddlewareChain(cc, s.snapshotMiddlewares(), s.dialAndRelay)
}

func (s *Server) dialAndRelay(cc *ConnContext) error {
	targets := cc.TargetAddrs()
	dialUpstream := func(dctx context.Context) (net.Conn, error) {
		perAttemptTimeout := 8 * time.Second
		if len(targets) > 1 {
			perAttemptTimeout = 4 * time.Second
		}
		var lastErr error
		for _, target := range targets {
			if dctx.Err() != nil {
				return nil, dctx.Err()
			}
			dialer := &net.Dialer{Timeout: perAttemptTimeout, KeepAlive: 30 * time.Second}
			conn, err := dialer.DialContext(dctx, "tcp", target)
			if err == nil {
				if tcpUp, ok := conn.(*net.TCPConn); ok {
					_ = tcpUp.SetNoDelay(true)
				}
				return conn, nil
			}
			lastErr = err
		}
		return nil, lastErr
	}

	var upstream net.Conn
	var err error
	if cc.CustomConnect != nil {
		upstream, err = cc.CustomConnect(dialUpstream)
		if err != nil {
			return err
		}
	} else {
		upstream, err = dialUpstream(cc.Ctx)
		if err != nil {
			_ = cc.ReplySOCKS5(0x04)
			return err
		}
		if err := cc.ReplySOCKS5(0x00); err != nil {
			_ = upstream.Close()
			return err
		}
	}
	cc.Upstream = upstream
	defer upstream.Close()

	// Full-duplex bidirectional relay
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		_, _ = io.Copy(upstream, cc.Client)
		if tcpUp, ok := upstream.(*net.TCPConn); ok {
			_ = tcpUp.CloseWrite()
		}
	}()
	go func() {
		defer wg.Done()
		_, _ = io.Copy(cc.Client, upstream)
		if tcpClient, ok := cc.Client.(*net.TCPConn); ok {
			_ = tcpClient.CloseWrite()
		}
	}()
	wg.Wait()
	return nil
}

// String helper for debug logs
func (s *Server) StatusString() string {
	return fmt.Sprintf("dpi=%v adblock=%v doh=%s", s.DPIEnabled.Load(), s.AdblockEnabled.Load(), s.Resolver.ActiveProvider())
}
