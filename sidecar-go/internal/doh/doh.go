package doh

import (
	"context"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"net/url"
	"sync"
	"time"
)

type cacheEntry struct {
	ip        string
	expiresAt time.Time
}

// Resolver resolves hostnames via Cloudflare DNS-over-HTTPS (1.1.1.1/dns-query) with TTL caching.
type Resolver struct {
	client *http.Client
	mu     sync.RWMutex
	cache  map[string]cacheEntry
}

type dohResponse struct {
	Status int `json:"Status"`
	Answer []struct {
		Type int    `json:"type"`
		TTL  int    `json:"TTL"`
		Data string `json:"data"`
	} `json:"Answer"`
}

func New() *Resolver {
	return &Resolver{
		client: &http.Client{
			Timeout: 5 * time.Second,
			Transport: &http.Transport{
				DialContext: (&net.Dialer{
					Timeout:   4 * time.Second,
					KeepAlive: 30 * time.Second,
				}).DialContext,
				MaxIdleConns:        32,
				IdleConnTimeout:     60 * time.Second,
				TLSHandshakeTimeout: 4 * time.Second,
			},
		},
		cache: make(map[string]cacheEntry),
	}
}

// Resolve returns an IPv4 (or IPv6) address for host using DoH, falling back to system DNS.
func (r *Resolver) Resolve(ctx context.Context, host string) (string, error) {
	if ip := net.ParseIP(host); ip != nil {
		return host, nil
	}

	r.mu.RLock()
	if entry, ok := r.cache[host]; ok && time.Now().Before(entry.expiresAt) {
		r.mu.RUnlock()
		return entry.ip, nil
	}
	r.mu.RUnlock()

	if ip, ttl, err := r.queryDoH(ctx, host, "A"); err == nil && ip != "" {
		r.putCache(host, ip, ttl)
		return ip, nil
	}

	if ip, ttl, err := r.queryDoH(ctx, host, "AAAA"); err == nil && ip != "" {
		r.putCache(host, ip, ttl)
		return ip, nil
	}

	// Fallback to system resolver
	addrs, err := net.DefaultResolver.LookupHost(ctx, host)
	if err != nil || len(addrs) == 0 {
		return "", fmt.Errorf("failed to resolve %s: %w", host, err)
	}
	r.putCache(host, addrs[0], 60)
	return addrs[0], nil
}

func (r *Resolver) queryDoH(ctx context.Context, host, qtype string) (string, int, error) {
	endpoint := fmt.Sprintf("https://1.1.1.1/dns-query?name=%s&type=%s", url.QueryEscape(host), qtype)
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, endpoint, nil)
	if err != nil {
		return "", 0, err
	}
	req.Header.Set("Accept", "application/dns-json")

	resp, err := r.client.Do(req)
	if err != nil {
		return "", 0, err
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return "", 0, fmt.Errorf("doh status %d", resp.StatusCode)
	}

	var dr dohResponse
	if err := json.NewDecoder(resp.Body).Decode(&dr); err != nil {
		return "", 0, err
	}

	wantType := 1
	if qtype == "AAAA" {
		wantType = 28
	}
	for _, ans := range dr.Answer {
		if ans.Type == wantType && net.ParseIP(ans.Data) != nil {
			ttl := ans.TTL
			if ttl < 30 {
				ttl = 30
			}
			if ttl > 600 {
				ttl = 600
			}
			return ans.Data, ttl, nil
		}
	}
	return "", 0, fmt.Errorf("no %s record for %s", qtype, host)
}

func (r *Resolver) putCache(host, ip string, ttl int) {
	r.mu.Lock()
	r.cache[host] = cacheEntry{
		ip:        ip,
		expiresAt: time.Now().Add(time.Duration(ttl) * time.Second),
	}
	r.mu.Unlock()
}
