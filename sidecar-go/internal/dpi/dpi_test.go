package dpi

import (
	"bytes"
	"context"
	"encoding/binary"
	"net"
	"testing"
	"time"
)

func buildTestClientHello(sni string) []byte {
	// Build SNI extension
	sniBytes := []byte(sni)
	sniExtBody := make([]byte, 2+1+2+len(sniBytes))
	binary.BigEndian.PutUint16(sniExtBody[0:2], uint16(1+2+len(sniBytes)))
	sniExtBody[2] = 0x00 // host_name
	binary.BigEndian.PutUint16(sniExtBody[3:5], uint16(len(sniBytes)))
	copy(sniExtBody[5:], sniBytes)

	exts := make([]byte, 4+len(sniExtBody))
	binary.BigEndian.PutUint16(exts[0:2], 0x0000) // SNI type
	binary.BigEndian.PutUint16(exts[2:4], uint16(len(sniExtBody)))
	copy(exts[4:], sniExtBody)

	// ClientHello body: Version(2) + Random(32) + SessionIDLen(1) + CipherSuites(4) + Comp(2) + ExtLen(2) + Exts
	body := make([]byte, 0, 128)
	body = append(body, 0x03, 0x03)              // TLS 1.2
	body = append(body, make([]byte, 32)...)     // Random
	body = append(body, 0x00)                    // SessionID len = 0
	body = append(body, 0x00, 0x02, 0x13, 0x01)  // 1 cipher suite
	body = append(body, 0x01, 0x00)              // 1 compression method
	body = append(body, byte(len(exts)>>8), byte(len(exts)))
	body = append(body, exts...)

	// Handshake header: Type=1 (ClientHello) + 3-byte length
	hs := make([]byte, 4+len(body))
	hs[0] = 0x01
	hs[1] = byte(len(body) >> 16)
	hs[2] = byte(len(body) >> 8)
	hs[3] = byte(len(body))
	copy(hs[4:], body)

	// TLS Record header: 0x16 0x03 0x01 + 2-byte length
	rec := make([]byte, 5+len(hs))
	rec[0] = 0x16
	rec[1] = 0x03
	rec[2] = 0x01
	binary.BigEndian.PutUint16(rec[3:5], uint16(len(hs)))
	copy(rec[5:], hs)
	return rec
}

func TestParseClientHelloSNIAndRecordSplit(t *testing.T) {
	ch := buildTestClientHello("discord.com")
	start, end, ok := ParseClientHelloSNI(ch)
	if !ok {
		t.Fatalf("expected SNI to be parsed")
	}
	got := string(ch[start:end])
	if got != "discord.com" {
		t.Fatalf("expected 'discord.com', got %q", got)
	}

	splitAt := chooseSNISplitOffset(ch)
	r1, r2, ok := SplitTLSRecord(ch, splitAt)
	if !ok {
		t.Fatalf("expected SplitTLSRecord to succeed")
	}
	if r1[0] != 0x16 || r2[0] != 0x16 {
		t.Fatalf("both split records must have handshake content type 0x16")
	}
	// Reassembling payloads must equal original handshake bytes
	reassembled := append(r1[5:], r2[5:]...)
	if !bytes.Equal(reassembled, ch[5:]) {
		t.Fatalf("reassembled TLS record payload does not match original")
	}
}

func TestAdaptiveEscalation(t *testing.T) {
	eng := NewEngine()
	eng.firstByteTTL = 500 * time.Millisecond

	ch := buildTestClientHello("example.org")

	// Simulate client sending ClientHello
	c1, c2 := net.Pipe()
	defer c1.Close()
	defer c2.Close()

	go func() {
		_, _ = c1.Write(ch)
	}()

	attempt := 0
	dialFn := func(ctx context.Context) (net.Conn, error) {
		attempt++
		u1, u2 := net.Pipe()
		if attempt == 1 {
			// Simulate ISP DPI immediately closing (RST/EOF) on ProfileSNISplit
			go func() {
				buf := make([]byte, 1024)
				_, _ = u2.Read(buf)
				_ = u2.Close()
			}()
		} else {
			// Succeed on ProfileTLSRecordSplit (attempt 2): read both TLS records before replying
			go func() {
				buf := make([]byte, 2048)
				_, _ = u2.Read(buf) // record 1
				_, _ = u2.Read(buf) // record 2
				_, _ = u2.Write([]byte{0x16, 0x03, 0x03, 0x00, 0x02, 0x02, 0x00})
			}()
		}
		return u1, nil
	}

	// Read echoed ServerHello on client side concurrently
	done := make(chan []byte, 1)
	go func() {
		buf := make([]byte, 64)
		n, _ := c1.Read(buf)
		done <- buf[:n]
	}()

	upstream, err := eng.ConnectWithAdaptiveDPI(context.Background(), c2, "example.org", dialFn)
	if err != nil {
		t.Fatalf("expected adaptive escalation to succeed, got: %v", err)
	}
	defer upstream.Close()

	if attempt != 2 {
		t.Fatalf("expected 2 attempts (escalation), got %d", attempt)
	}
	if eng.preferredProfile("example.org") != ProfileTLSRecordSplit {
		t.Fatalf("expected cached profile to be tls-record-split, got %s", eng.preferredProfile("example.org"))
	}

	resp := <-done
	if len(resp) == 0 || resp[0] != 0x16 {
		t.Fatalf("expected ServerHello forwarded to client, got %x", resp)
	}
}
