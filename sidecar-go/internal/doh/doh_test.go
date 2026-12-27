package doh

import (
	"context"
	"encoding/binary"
	"errors"
	"net"
	"net/http"
	"net/http/httptest"
	"testing"
)

func buildMockAResponse(req []byte, ip4 net.IP, ttl uint32) []byte {
	resp := make([]byte, len(req))
	copy(resp, req)
	// QR=1, RD=1, RA=1, RCODE=0
	resp[2] = 0x81
	resp[3] = 0x80
	// ANCOUNT = 1
	binary.BigEndian.PutUint16(resp[6:8], 1)

	// Answer: pointer to name at offset 12 (0xC00C), TYPE=A(1), CLASS=IN(1), TTL, RDLEN=4, IP
	ans := make([]byte, 16)
	ans[0] = 0xC0
	ans[1] = 0x0C
	binary.BigEndian.PutUint16(ans[2:4], qtypeA)
	binary.BigEndian.PutUint16(ans[4:6], 1)
	binary.BigEndian.PutUint32(ans[6:10], ttl)
	binary.BigEndian.PutUint16(ans[10:12], 4)
	copy(ans[12:16], ip4.To4())

	return append(resp, ans...)
}

func TestBuildAndParseDNSQuery(t *testing.T) {
	req, err := buildDNSQuery("example.com", qtypeA)
	if err != nil {
		t.Fatalf("buildDNSQuery failed: %v", err)
	}
	resp := buildMockAResponse(req, net.ParseIP("93.184.216.34"), 120)

	ip, ttl, err := parseDNSResponse(resp, qtypeA)
	if err != nil {
		t.Fatalf("parseDNSResponse failed: %v", err)
	}
	if ip != "93.184.216.34" {
		t.Fatalf("expected 93.184.216.34, got %s", ip)
	}
	if ttl != 120 {
		t.Fatalf("expected ttl 120, got %d", ttl)
	}
}

func TestFailoverAndFailClosed(t *testing.T) {
	badSrv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		http.Error(w, "blocked", http.StatusServiceUnavailable)
	}))
	defer badSrv.Close()

	goodSrv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Content-Type") != "application/dns-message" {
			http.Error(w, "bad content type", http.StatusBadRequest)
			return
		}
		buf := make([]byte, 512)
		n, _ := r.Body.Read(buf)
		w.Header().Set("Content-Type", "application/dns-message")
		_, _ = w.Write(buildMockAResponse(buf[:n], net.ParseIP("1.2.3.4"), 300))
	}))
	defer goodSrv.Close()

	res := NewWithProviders([]struct{ Name, Endpoint string }{
		{Name: "bad", Endpoint: badSrv.URL},
		{Name: "good", Endpoint: goodSrv.URL},
	})

	ip, err := res.Resolve(context.Background(), "blocked-site.test")
	if err != nil {
		t.Fatalf("expected failover success, got err: %v", err)
	}
	if ip != "1.2.3.4" {
		t.Fatalf("expected 1.2.3.4, got %s", ip)
	}
	if res.ActiveProvider() != "good" {
		t.Fatalf("expected active provider 'good', got %q", res.ActiveProvider())
	}

	// Fail-closed test: all providers down must return ErrAllProviders (never system DNS)
	resClosed := NewWithProviders([]struct{ Name, Endpoint string }{
		{Name: "bad1", Endpoint: badSrv.URL},
	})
	_, err = resClosed.Resolve(context.Background(), "localhost.invalid")
	if !errors.Is(err, ErrAllProviders) {
		t.Fatalf("expected ErrAllProviders (fail-closed), got %v", err)
	}
}
