package proxy

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/doh"
)

// Server implements a thread-safe SOCKS5 proxy with atomic DPI Shield and Network AdBlocker toggles.
type Server struct {
	Addr           string
	DPIEnabled     atomic.Bool
	AdblockEnabled atomic.Bool
	Blocker        *adblock.Blocker
	Resolver       *doh.Resolver
}

func NewServer(addr string, blocker *adblock.Blocker, resolver *doh.Resolver) *Server {
	s := &Server{
		Addr:     addr,
		Blocker:  blocker,
		Resolver: resolver,
	}
	s.DPIEnabled.Store(false)
	s.AdblockEnabled.Store(true)
	return s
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
	defer client.Close()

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

	// 3. Network AdBlocker Sinkhole Check
	if s.AdblockEnabled.Load() && s.Blocker.IsBlocked(host) {
		// 0x02: Connection not allowed by ruleset
		_, _ = client.Write([]byte{0x05, 0x02, 0x00, 0x01, 0, 0, 0, 0, 0, 0})
		return
	}

	// 4. Dial Upstream (DPI Shield vs Pass-through)
	dpiOn := s.DPIEnabled.Load() && !isLocalhost(host)
	dialAddr := net.JoinHostPort(host, strconv.Itoa(port))

	if dpiOn {
		resolveCtx, cancel := context.WithTimeout(ctx, 5*time.Second)
		ip, err := s.Resolver.Resolve(resolveCtx, host)
		cancel()
		if err == nil && ip != "" {
			dialAddr = net.JoinHostPort(ip, strconv.Itoa(port))
		}
	}

	upstream, err := net.DialTimeout("tcp", dialAddr, 10*time.Second)
	if err != nil {
		// 0x04: Host unreachable
		_, _ = client.Write([]byte{0x05, 0x04, 0x00, 0x01, 0, 0, 0, 0, 0, 0})
		return
	}
	defer upstream.Close()

	if tcpUp, ok := upstream.(*net.TCPConn); ok {
		_ = tcpUp.SetNoDelay(true)
	}

	// Reply success: [0x05, 0x00, 0x00, 0x01, 0,0,0,0, 0,0]
	if _, err := client.Write([]byte{0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0}); err != nil {
		return
	}

	// 5. DPI Shield TLS ClientHello Fragmentation (SNI Split)
	if dpiOn && port == 443 {
		if err := forwardFirstPacketFragmented(client, upstream); err != nil {
			return
		}
	}

	// 6. Full-duplex bidirectional relay
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		_, _ = io.Copy(upstream, client)
		if tcpUp, ok := upstream.(*net.TCPConn); ok {
			_ = tcpUp.CloseWrite()
		}
	}()
	go func() {
		defer wg.Done()
		_, _ = io.Copy(client, upstream)
		if tcpClient, ok := client.(*net.TCPConn); ok {
			_ = tcpClient.CloseWrite()
		}
	}()
	wg.Wait()
}

// forwardFirstPacketFragmented reads the initial payload from client; if it's a TLS ClientHello
// (0x16 0x03 ...), it splits it into small TCP segments with TCP_NODELAY to bypass SNI DPI.
func forwardFirstPacketFragmented(client, upstream net.Conn) error {
	_ = client.SetReadDeadline(time.Now().Add(5 * time.Second))
	buf := make([]byte, 16384)
	n, err := client.Read(buf)
	_ = client.SetReadDeadline(time.Time{})
	if err != nil {
		return err
	}
	data := buf[:n]

	// Check if TLS Handshake record (ContentType 0x16, Version 0x03 0x01..0x04)
	if n > 10 && data[0] == 0x16 && data[1] == 0x03 {
		// Split TLS record header + ClientHello into small fragments so SNI spans segments
		chunkSizes := []int{2, 3, 4, 5, 8}
		offset := 0
		for _, sz := range chunkSizes {
			if offset >= n {
				break
			}
			end := offset + sz
			if end > n {
				end = n
			}
			if _, werr := upstream.Write(data[offset:end]); werr != nil {
				return werr
			}
			offset = end
			time.Sleep(1 * time.Millisecond)
		}
		// Send remaining ClientHello in 16-byte chunks to ensure SNI extension is split
		for offset < n {
			end := offset + 16
			if end > n {
				end = n
			}
			if _, werr := upstream.Write(data[offset:end]); werr != nil {
				return werr
			}
			offset = end
		}
		return nil
	}

	_, err = upstream.Write(data)
	return err
}

func isLocalhost(host string) bool {
	if host == "localhost" || host == "127.0.0.1" || host == "::1" {
		return true
	}
	if ip := net.ParseIP(host); ip != nil && ip.IsLoopback() {
		return true
	}
	return false
}

// String helper for debug logs
func (s *Server) StatusString() string {
	return fmt.Sprintf("dpi=%v adblock=%v", s.DPIEnabled.Load(), s.AdblockEnabled.Load())
}
