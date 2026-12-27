package doh

import (
	"context"
	"encoding/binary"
	"errors"
	"net"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

func buildMockMultiAResponse(req []byte, ips []net.IP, ttl uint32) []byte {
	resp := make([]byte, len(req))
	copy(resp, req)
	resp[2] = 0x81
	resp[3] = 0x80
	binary.BigEndian.PutUint16(resp[6:8], uint16(len(ips)))

	for _, ip4 := range ips {
		ans := make([]byte, 16)
		ans[0] = 0xC0
		ans[1] = 0x0C
		binary.BigEndian.PutUint16(ans[2:4], qtypeA)
		binary.BigEndian.PutUint16(ans[4:6], 1)
		binary.BigEndian.PutUint32(ans[6:10], ttl)
		binary.BigEndian.PutUint16(ans[10:12], 4)
		copy(ans[12:16], ip4.To4())
		resp = append(resp, ans...)
	}
	return resp
}

func TestBuildAndParseMultiIPDNSQuery(t *testing.T) {
	req, err := buildDNSQuery("example.com", qtypeA)
	if err != nil {
		t.Fatalf("buildDNSQuery failed: %v", err)
	}
	resp := buildMockMultiAResponse(req, []net.IP{
		net.ParseIP("93.184.216.34"),
		net.ParseIP("93.184.216.35"),
	}, 120)

	ips, ttl, err := parseDNSResponse(resp, qtypeA)
	if err != nil {
		t.Fatalf("parseDNSResponse failed: %v", err)
	}
	if len(ips) != 2 || ips[0] != "93.184.216.34" || ips[1] != "93.184.216.35" {
		t.Fatalf("expected 2 IPs, got %v", ips)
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
		_, _ = w.Write(buildMockMultiAResponse(buf[:n], []net.IP{
			net.ParseIP("1.2.3.4"),
			net.ParseIP("1.2.3.5"),
		}, 300))
	}))
	defer goodSrv.Close()

	res := NewWithProviders([]struct{ Name, Endpoint string }{
		{Name: "bad", Endpoint: badSrv.URL},
		{Name: "good", Endpoint: goodSrv.URL},
	})

	ips, err := res.ResolveAll(context.Background(), "blocked-site.test")
	if err != nil {
		t.Fatalf("expected failover success, got err: %v", err)
	}
	if len(ips) != 2 || ips[0] != "1.2.3.4" || ips[1] != "1.2.3.5" {
		t.Fatalf("expected [1.2.3.4 1.2.3.5], got %v", ips)
	}
	if res.ActiveProvider() != "good" {
		t.Fatalf("expected active provider 'good', got %q", res.ActiveProvider())
	}

	resClosed := NewWithProviders([]struct{ Name, Endpoint string }{
		{Name: "bad1", Endpoint: badSrv.URL},
	})
	_, err = resClosed.ResolveAll(context.Background(), "localhost.invalid")
	if !errors.Is(err, ErrAllProviders) {
		t.Fatalf("expected ErrAllProviders (fail-closed), got %v", err)
	}
}

func TestCacheEvictsExpiredAndEnforcesBound(t *testing.T) {
	res := NewWithProviders(nil)
	res.maxCacheEntries = 3

	// Insert 2 already-expired entries
	past := time.Now().Add(-10 * time.Second)
	res.mu.Lock()
	res.cache["old1.test"] = cacheEntry{ips: []string{"1.1.1.1"}, expiresAt: past}
	res.cache["old2.test"] = cacheEntry{ips: []string{"1.1.1.2"}, expiresAt: past}
	res.lastSweep = time.Now().Add(-10 * time.Minute)
	res.mu.Unlock()

	// Inserting a fresh entry should trigger sweep and remove expired entries
	res.putCache("fresh1.test", []string{"2.2.2.1"}, 60)
	if res.CacheLen() != 1 {
		t.Fatalf("expected expired entries to be swept (len=1), got %d", res.CacheLen())
	}

	// Inserting more than maxCacheEntries (3) must keep cache bounded at <= 3
	res.putCache("fresh2.test", []string{"2.2.2.2"}, 60)
	res.putCache("fresh3.test", []string{"2.2.2.3"}, 60)
	res.putCache("fresh4.test", []string{"2.2.2.4"}, 60)
	if res.CacheLen() > 3 {
		t.Fatalf("expected cache bounded to <= 3, got %d", res.CacheLen())
	}
}
