package doh

import (
	"bytes"
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"sort"
	"strings"
	"sync"
	"time"
)

const (
	qtypeA    uint16 = 1
	qtypeAAAA uint16 = 28

	defaultMaxCacheEntries = 2048
	cacheSweepInterval     = 5 * time.Minute
)

var (
	ErrNoRecord     = errors.New("doh: no matching dns record")
	ErrNXDomain     = errors.New("doh: domain does not exist (NXDOMAIN)")
	ErrAllProviders = errors.New("doh: all providers failed (fail-closed)")
)

type cacheEntry struct {
	ips       []string
	expiresAt time.Time
}

type providerState struct {
	name          string
	endpoint      string
	failCount     int
	cooldownUntil time.Time
	lastLatency   time.Duration
}

// Resolver resolves hostnames using a pool of bootstrap-IP RFC 8484 DoH providers
// with multi-IP responses, automatic health tracking, failover, bounded TTL caching, and fail-closed semantics.
type Resolver struct {
	client *http.Client

	mu              sync.RWMutex
	cache           map[string]cacheEntry
	maxCacheEntries int
	lastSweep       time.Time
	providers       []*providerState
	activeProvider  string
}

// New creates a Multi-DoH Resolver using IP-SAN bootstrap endpoints (zero system DNS dependency).
func New() *Resolver {
	return NewWithProviders([]struct{ Name, Endpoint string }{
		{Name: "cloudflare", Endpoint: "https://1.1.1.1/dns-query"},
		{Name: "google", Endpoint: "https://8.8.8.8/dns-query"},
		{Name: "quad9", Endpoint: "https://9.9.9.9/dns-query"},
		{Name: "adguard", Endpoint: "https://94.140.14.14/dns-query"},
		{Name: "dns-sb", Endpoint: "https://185.222.222.222/dns-query"},
	})
}

// NewWithProviders allows custom provider lists (useful for testing or user overrides).
func NewWithProviders(list []struct{ Name, Endpoint string }) *Resolver {
	provs := make([]*providerState, 0, len(list))
	for _, p := range list {
		provs = append(provs, &providerState{
			name:     p.Name,
			endpoint: p.Endpoint,
		})
	}
	active := ""
	if len(provs) > 0 {
		active = provs[0].name
	}
	return &Resolver{
		client: &http.Client{
			Timeout: 3 * time.Second,
			Transport: &http.Transport{
				DialContext: (&net.Dialer{
					Timeout:   2500 * time.Millisecond,
					KeepAlive: 30 * time.Second,
				}).DialContext,
				MaxIdleConns:        32,
				MaxIdleConnsPerHost: 8,
				IdleConnTimeout:     60 * time.Second,
				TLSHandshakeTimeout: 2500 * time.Millisecond,
				ForceAttemptHTTP2:   true,
			},
		},
		cache:           make(map[string]cacheEntry),
		maxCacheEntries: defaultMaxCacheEntries,
		lastSweep:       time.Now(),
		providers:       provs,
		activeProvider:  active,
	}
}

// ActiveProvider returns the name of the last healthy DoH provider used.
func (r *Resolver) ActiveProvider() string {
	r.mu.RLock()
	defer r.mu.RUnlock()
	return r.activeProvider
}

// CacheLen returns the current number of entries in the DNS cache.
func (r *Resolver) CacheLen() int {
	r.mu.RLock()
	defer r.mu.RUnlock()
	return len(r.cache)
}

// Resolve returns the first resolved IP address for host (convenience wrapper over ResolveAll).
func (r *Resolver) Resolve(ctx context.Context, host string) (string, error) {
	ips, err := r.ResolveAll(ctx, host)
	if err != nil || len(ips) == 0 {
		return "", err
	}
	return ips[0], nil
}

// ResolveAll returns all resolved IPv4 (or IPv6) addresses for host using the DoH provider pool.
// It is strictly fail-closed: it never silently falls back to unencrypted system DNS.
func (r *Resolver) ResolveAll(ctx context.Context, host string) ([]string, error) {
	host = strings.TrimSuffix(strings.ToLower(strings.TrimSpace(host)), ".")
	if host == "" {
		return nil, errors.New("doh: empty host")
	}
	if ip := net.ParseIP(host); ip != nil {
		return []string{host}, nil
	}

	now := time.Now()
	r.mu.RLock()
	entry, ok := r.cache[host]
	r.mu.RUnlock()
	if ok {
		if now.Before(entry.expiresAt) {
			out := make([]string, len(entry.ips))
			copy(out, entry.ips)
			return out, nil
		}
		// Lazy delete of expired entry
		r.mu.Lock()
		if cur, still := r.cache[host]; still && !now.Before(cur.expiresAt) {
			delete(r.cache, host)
		}
		r.mu.Unlock()
	}

	ordered := r.orderedProviders()
	if len(ordered) == 0 {
		return nil, ErrAllProviders
	}

	var lastErr error
	for _, prov := range ordered {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}

		start := time.Now()
		ips, ttl, err := r.queryProvider(ctx, prov, host, qtypeA)
		if err == nil && len(ips) > 0 {
			r.markHealthy(prov, time.Since(start))
			r.putCache(host, ips, ttl)
			return ips, nil
		}

		// Authoritative NXDOMAIN from a healthy provider — no need to fail over.
		if errors.Is(err, ErrNXDomain) {
			r.markHealthy(prov, time.Since(start))
			return nil, fmt.Errorf("doh: %s: %w", host, ErrNXDomain)
		}

		// Provider responded cleanly with no A record — try AAAA on the same provider.
		if errors.Is(err, ErrNoRecord) {
			ips6, ttl6, err6 := r.queryProvider(ctx, prov, host, qtypeAAAA)
			if err6 == nil && len(ips6) > 0 {
				r.markHealthy(prov, time.Since(start))
				r.putCache(host, ips6, ttl6)
				return ips6, nil
			}
			if errors.Is(err6, ErrNoRecord) || errors.Is(err6, ErrNXDomain) {
				r.markHealthy(prov, time.Since(start))
				return nil, fmt.Errorf("doh: no A/AAAA record for %s", host)
			}
			err = err6
		}

		// Network/TLS/HTTP error — penalize provider and fail over to the next one.
		r.markFailed(prov, err)
		lastErr = err
	}

	if lastErr != nil {
		return nil, fmt.Errorf("%w: %v", ErrAllProviders, lastErr)
	}
	return nil, ErrAllProviders
}

func (r *Resolver) orderedProviders() []*providerState {
	r.mu.RLock()
	defer r.mu.RUnlock()

	now := time.Now()
	healthy := make([]*providerState, 0, len(r.providers))
	cooling := make([]*providerState, 0, len(r.providers))

	for _, p := range r.providers {
		if now.Before(p.cooldownUntil) {
			cooling = append(cooling, p)
		} else {
			healthy = append(healthy, p)
		}
	}

	sort.SliceStable(healthy, func(i, j int) bool {
		if healthy[i].failCount != healthy[j].failCount {
			return healthy[i].failCount < healthy[j].failCount
		}
		if healthy[i].lastLatency > 0 && healthy[j].lastLatency > 0 {
			return healthy[i].lastLatency < healthy[j].lastLatency
		}
		return false
	})

	sort.SliceStable(cooling, func(i, j int) bool {
		return cooling[i].cooldownUntil.Before(cooling[j].cooldownUntil)
	})

	return append(healthy, cooling...)
}

func (r *Resolver) markHealthy(p *providerState, latency time.Duration) {
	r.mu.Lock()
	p.failCount = 0
	p.cooldownUntil = time.Time{}
	p.lastLatency = latency
	r.activeProvider = p.name
	r.mu.Unlock()
}

func (r *Resolver) markFailed(p *providerState, err error) {
	r.mu.Lock()
	p.failCount++
	backoff := 15 * time.Second * time.Duration(1<<min(p.failCount-1, 3))
	if backoff > 120*time.Second {
		backoff = 120 * time.Second
	}
	p.cooldownUntil = time.Now().Add(backoff)
	log.Printf("[doh] provider %s failed (count=%d, cooldown=%s): %v", p.name, p.failCount, backoff, err)
	r.mu.Unlock()
}

func (r *Resolver) queryProvider(ctx context.Context, prov *providerState, host string, qtype uint16) ([]string, int, error) {
	wireReq, err := buildDNSQuery(host, qtype)
	if err != nil {
		return nil, 0, err
	}

	qctx, cancel := context.WithTimeout(ctx, 2500*time.Millisecond)
	defer cancel()

	req, err := http.NewRequestWithContext(qctx, http.MethodPost, prov.endpoint, bytes.NewReader(wireReq))
	if err != nil {
		return nil, 0, err
	}
	req.Header.Set("Content-Type", "application/dns-message")
	req.Header.Set("Accept", "application/dns-message")

	resp, err := r.client.Do(req)
	if err != nil {
		return nil, 0, err
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return nil, 0, fmt.Errorf("doh http status %d from %s", resp.StatusCode, prov.name)
	}

	wireResp, err := io.ReadAll(io.LimitReader(resp.Body, 65536))
	if err != nil {
		return nil, 0, err
	}

	return parseDNSResponse(wireResp, qtype)
}

func (r *Resolver) putCache(host string, ips []string, ttl int) {
	now := time.Now()
	stored := make([]string, len(ips))
	copy(stored, ips)

	r.mu.Lock()
	defer r.mu.Unlock()

	if len(r.cache) >= r.maxCacheEntries || now.Sub(r.lastSweep) >= cacheSweepInterval {
		r.evictExpiredLocked(now)
	}
	if len(r.cache) >= r.maxCacheEntries {
		r.evictOldestLocked(len(r.cache) - r.maxCacheEntries + 1)
	}

	r.cache[host] = cacheEntry{
		ips:       stored,
		expiresAt: now.Add(time.Duration(ttl) * time.Second),
	}
}

func (r *Resolver) evictExpiredLocked(now time.Time) {
	for k, v := range r.cache {
		if !now.Before(v.expiresAt) {
			delete(r.cache, k)
		}
	}
	r.lastSweep = now
}

func (r *Resolver) evictOldestLocked(count int) {
	if count <= 0 || len(r.cache) == 0 {
		return
	}
	type item struct {
		key       string
		expiresAt time.Time
	}
	items := make([]item, 0, len(r.cache))
	for k, v := range r.cache {
		items = append(items, item{key: k, expiresAt: v.expiresAt})
	}
	sort.Slice(items, func(i, j int) bool {
		return items[i].expiresAt.Before(items[j].expiresAt)
	})
	if count > len(items) {
		count = len(items)
	}
	for i := 0; i < count; i++ {
		delete(r.cache, items[i].key)
	}
}

// buildDNSQuery encodes a standard RFC 1035 / RFC 8484 DNS query packet.
func buildDNSQuery(host string, qtype uint16) ([]byte, error) {
	labels := strings.Split(host, ".")
	buf := make([]byte, 0, 64)

	buf = append(buf,
		0x00, 0x00, // ID
		0x01, 0x00, // Flags: standard query, recursion desired
		0x00, 0x01, // QDCOUNT = 1
		0x00, 0x00, // ANCOUNT = 0
		0x00, 0x00, // NSCOUNT = 0
		0x00, 0x00, // ARCOUNT = 0
	)

	for _, label := range labels {
		if label == "" {
			continue
		}
		if len(label) > 63 {
			return nil, fmt.Errorf("doh: label too long: %s", label)
		}
		buf = append(buf, byte(len(label)))
		buf = append(buf, label...)
	}
	buf = append(buf, 0x00)

	buf = append(buf, byte(qtype>>8), byte(qtype), 0x00, 0x01)
	return buf, nil
}

// parseDNSResponse parses an RFC 1035 DNS wire response and extracts all matching IPs and minimum clamped TTL.
func parseDNSResponse(msg []byte, wantType uint16) ([]string, int, error) {
	if len(msg) < 12 {
		return nil, 0, errors.New("doh: truncated dns header")
	}

	rcode := msg[3] & 0x0F
	if rcode == 3 {
		return nil, 0, ErrNXDomain
	}
	if rcode != 0 {
		return nil, 0, fmt.Errorf("doh: dns rcode %d", rcode)
	}

	qdCount := int(binary.BigEndian.Uint16(msg[4:6]))
	anCount := int(binary.BigEndian.Uint16(msg[6:8]))

	offset := 12
	for i := 0; i < qdCount; i++ {
		next, err := skipDNSName(msg, offset)
		if err != nil {
			return nil, 0, err
		}
		offset = next + 4
		if offset > len(msg) {
			return nil, 0, errors.New("doh: truncated question")
		}
	}

	var ips []string
	seen := make(map[string]struct{})
	minTTL := 600

	for i := 0; i < anCount; i++ {
		next, err := skipDNSName(msg, offset)
		if err != nil {
			return nil, 0, err
		}
		offset = next
		if offset+10 > len(msg) {
			return nil, 0, errors.New("doh: truncated answer header")
		}

		rtype := binary.BigEndian.Uint16(msg[offset : offset+2])
		ttl := int(binary.BigEndian.Uint32(msg[offset+4 : offset+8]))
		rdlen := int(binary.BigEndian.Uint16(msg[offset+8 : offset+10]))
		offset += 10

		if offset+rdlen > len(msg) {
			return nil, 0, errors.New("doh: truncated rdata")
		}
		rdata := msg[offset : offset+rdlen]
		offset += rdlen

		if rtype == wantType {
			var ipStr string
			if wantType == qtypeA && rdlen == 4 {
				ipStr = net.IP(rdata).String()
			} else if wantType == qtypeAAAA && rdlen == 16 {
				ipStr = net.IP(rdata).String()
			}
			if ipStr != "" {
				if _, dup := seen[ipStr]; !dup {
					seen[ipStr] = struct{}{}
					ips = append(ips, ipStr)
				}
				cTTL := clampTTL(ttl)
				if cTTL < minTTL {
					minTTL = cTTL
				}
			}
		}
	}

	if len(ips) == 0 {
		return nil, 0, ErrNoRecord
	}
	return ips, minTTL, nil
}

func skipDNSName(msg []byte, offset int) (int, error) {
	for {
		if offset >= len(msg) {
			return 0, errors.New("doh: truncated name")
		}
		length := msg[offset]
		if length == 0 {
			return offset + 1, nil
		}
		if length&0xC0 == 0xC0 {
			if offset+2 > len(msg) {
				return 0, errors.New("doh: truncated compression pointer")
			}
			return offset + 2, nil
		}
		offset += 1 + int(length)
	}
}

func clampTTL(ttl int) int {
	if ttl < 30 {
		return 30
	}
	if ttl > 600 {
		return 600
	}
	return ttl
}
