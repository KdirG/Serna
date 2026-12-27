package adblock

import (
	"bufio"
	"context"
	"encoding/json"
	"io"
	"log"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"
)

type externalSource struct {
	name     string
	url      string
	filename string
}

var externalSources = []externalSource{
	{
		name:     "StevenBlack",
		url:      "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts",
		filename: "stevenblack-hosts.txt",
	},
	{
		name:     "OISD-Small",
		url:      "https://small.oisd.nl/domainswild2",
		filename: "oisd-small-domains.txt",
	},
}

// Blocker provides fast O(1) domain and subdomain lookup for network-level ad blocking,
// backed by embedded rules, periodic StevenBlack + OISD updates, and a persistent per-site allowlist.
type Blocker struct {
	mu        sync.RWMutex
	domains   map[string]struct{}
	allowlist map[string]struct{}
	cacheDir  string
}

var defaultBlockedDomains = []string{
	// Google / YouTube Ads & Trackers
	"doubleclick.net",
	"googlesyndication.com",
	"googleadservices.com",
	"adservice.google.com",
	"pagead2.googlesyndication.com",
	"tpc.googlesyndication.com",
	"googleads.g.doubleclick.net",
	"pubads.g.doubleclick.net",
	"securepubads.g.doubleclick.net",
	"ads.youtube.com",
	"google-analytics.com",
	"googletagmanager.com",
	"googletagservices.com",
	"imasdk.googleapis.com",

	// Major Ad Networks & Exchanges
	"adnxs.com",
	"amazon-adsystem.com",
	"criteo.com",
	"criteo.net",
	"pubmatic.com",
	"rubiconproject.com",
	"openx.net",
	"taboola.com",
	"outbrain.com",
	"mgid.com",
	"revcontent.com",
	"media.net",
	"casalemedia.com",
	"bidswitch.net",
	"advertising.com",
	"adroll.com",
	"smartadserver.com",
	"sharethrough.com",
	"indexww.com",
	"lijit.com",
	"33across.com",
	"triplelift.com",
	"yieldmo.com",
	"zedo.com",
	"popads.net",
	"propellerads.com",
	"adsterra.com",
	"exoclick.com",
	"juicyads.com",
	"trafficjunky.net",
	"adform.net",
	"adsrvr.org",
	"rlcdn.com",
	"demdex.net",
	"krxd.net",
	"bluekai.com",
	"exelator.com",
	"turn.com",
	"mathtag.com",
	"eyeota.net",
	"tapad.com",
	"spotxchange.com",
	"teads.tv",
	"gumgum.com",
	"kargo.com",
	"sonobi.com",
	"sovrn.com",
	"undertone.com",
	"contextweb.com",
	"rhythmone.com",
	"conversantmedia.com",
	"flashtalking.com",
	"serving-sys.com",
	"sizmek.com",

	// Social & Cross-Site Trackers
	"ads.twitter.com",
	"ads-api.twitter.com",
	"analytics.twitter.com",
	"ads.linkedin.com",
	"px.ads.linkedin.com",
	"analytics.tiktok.com",
	"ads.tiktok.com",
	"ads.pinterest.com",
	"ct.pinterest.com",
	"ads.reddit.com",
	"events.redditmedia.com",
	"an.facebook.com",
	"pixel.facebook.com",

	// Telemetry & Analytics
	"scorecardresearch.com",
	"quantserve.com",
	"moatads.com",
	"adsafeprotected.com",
	"doubleverify.com",
	"hotjar.com",
	"mouseflow.com",
	"fullstory.com",
	"mixpanel.com",
	"segment.io",
	"segment.com",
	"amplitude.com",
	"chartbeat.com",
	"chartbeat.net",
	"newrelic.com",
	"bam.nr-data.net",
	"omtrdc.net",
	"2o7.net",
	"branch.io",
	"app.link",
	"adjust.com",
	"appsflyer.com",
	"onesignal.com",
	"bugsnag.com",
	"crazyegg.com",
	"optimizely.com",
	"kissmetrics.com",
	"heapanalytics.com",
	"clarity.ms",
	"bat.bing.com",
	"ads.yahoo.com",
	"analytics.yahoo.com",
	"mc.yandex.ru",
	"an.yandex.ru",
}

// New creates a Blocker preloaded with the embedded domain list and persisted allowlist.
func New() *Blocker {
	return NewWithDir(defaultCacheDir())
}

// NewWithDir creates a Blocker storing cache and allowlist files inside dir (useful for tests).
func NewWithDir(dir string) *Blocker {
	m := make(map[string]struct{}, len(defaultBlockedDomains)*2)
	for _, d := range defaultBlockedDomains {
		m[strings.ToLower(strings.TrimSpace(d))] = struct{}{}
	}
	b := &Blocker{
		domains:   m,
		allowlist: make(map[string]struct{}),
		cacheDir:  dir,
	}
	b.loadAllowlist()
	return b
}

// Count returns the number of loaded blocked domains.
func (b *Blocker) Count() int {
	b.mu.RLock()
	defer b.mu.RUnlock()
	return len(b.domains)
}

// AllowedDomains returns a sorted copy of all user-allowlisted domains.
func (b *Blocker) AllowedDomains() []string {
	b.mu.RLock()
	out := make([]string, 0, len(b.allowlist))
	for d := range b.allowlist {
		out = append(out, d)
	}
	b.mu.RUnlock()
	sort.Strings(out)
	return out
}

// AllowDomain adds a domain (or URL's host) to the persistent allowlist so it and its subdomains bypass AdBlock.
func (b *Blocker) AllowDomain(raw string) []string {
	dom := normalizeDomain(raw)
	if dom == "" {
		return b.AllowedDomains()
	}
	b.mu.Lock()
	b.allowlist[dom] = struct{}{}
	b.mu.Unlock()
	b.saveAllowlist()
	return b.AllowedDomains()
}

// RemoveAllowedDomain removes a domain from the persistent allowlist.
func (b *Blocker) RemoveAllowedDomain(raw string) []string {
	dom := normalizeDomain(raw)
	if dom == "" {
		return b.AllowedDomains()
	}
	b.mu.Lock()
	delete(b.allowlist, dom)
	b.mu.Unlock()
	b.saveAllowlist()
	return b.AllowedDomains()
}

// IsBlocked returns true if host (or any parent domain) is in the blocklist and NOT in the allowlist.
func (b *Blocker) IsBlocked(host string) bool {
	h := strings.ToLower(strings.TrimSpace(host))
	h = strings.TrimSuffix(h, ".")
	if h == "" || h == "localhost" || h == "127.0.0.1" || h == "::1" {
		return false
	}

	b.mu.RLock()
	defer b.mu.RUnlock()

	if matchesDomainSet(h, b.allowlist) {
		return false
	}
	return matchesDomainSet(h, b.domains)
}

func matchesDomainSet(host string, set map[string]struct{}) bool {
	if len(set) == 0 {
		return false
	}
	h := host
	if _, ok := set[h]; ok {
		return true
	}
	for {
		idx := strings.IndexByte(h, '.')
		if idx == -1 || idx == len(h)-1 {
			break
		}
		h = h[idx+1:]
		if _, ok := set[h]; ok {
			return true
		}
	}
	return false
}

// StartPeriodicRefresh loads cached StevenBlack & OISD blocklists immediately, refreshes
// any stale (>24h) lists asynchronously, and repeats every 24 hours until ctx is cancelled.
func (b *Blocker) StartPeriodicRefresh(ctx context.Context) {
	go func() {
		b.refreshAll(ctx)
		ticker := time.NewTicker(24 * time.Hour)
		defer ticker.Stop()
		for {
			select {
			case <-ctx.Done():
				return
			case <-ticker.C:
				b.refreshAll(ctx)
			}
		}
	}()
}

func (b *Blocker) refreshAll(ctx context.Context) {
	if b.cacheDir == "" {
		return
	}
	_ = os.MkdirAll(b.cacheDir, 0o755)

	// 1. Load any existing cached lists right away so protection is instant
	b.rebuildFromCachedFiles()

	// 2. Download any missing or stale (>24h) source
	anyUpdated := false
	for _, src := range externalSources {
		if ctx.Err() != nil {
			return
		}
		dest := filepath.Join(b.cacheDir, src.filename)
		needDownload := true
		if info, err := os.Stat(dest); err == nil && time.Since(info.ModTime()) < 24*time.Hour {
			needDownload = false
		}
		if needDownload {
			if err := downloadFile(ctx, src.url, dest); err != nil {
				log.Printf("[adblock] %s update skipped: %v", src.name, err)
				continue
			}
			anyUpdated = true
			log.Printf("[adblock] downloaded fresh %s blocklist", src.name)
		}
	}

	if anyUpdated {
		b.rebuildFromCachedFiles()
	}
}

func (b *Blocker) rebuildFromCachedFiles() {
	merged := make(map[string]struct{}, 120000)
	for _, d := range defaultBlockedDomains {
		merged[strings.ToLower(strings.TrimSpace(d))] = struct{}{}
	}

	loadedSources := 0
	for _, src := range externalSources {
		path := filepath.Join(b.cacheDir, src.filename)
		if n, err := parseBlocklistFile(path, merged); err == nil && n > 0 {
			loadedSources++
		}
	}

	b.mu.Lock()
	b.domains = merged
	b.mu.Unlock()

	if loadedSources > 0 {
		log.Printf("[adblock] active blocklist rebuilt from %d external source(s) (%d domains total)", loadedSources, len(merged))
	}
}

func defaultCacheDir() string {
	dir, err := os.UserCacheDir()
	if err != nil {
		return ""
	}
	appDir := filepath.Join(dir, "serna-browser")
	_ = os.MkdirAll(appDir, 0o755)
	return appDir
}

func (b *Blocker) allowlistPath() string {
	if b.cacheDir == "" {
		return ""
	}
	return filepath.Join(b.cacheDir, "adblock-allowlist.json")
}

func (b *Blocker) loadAllowlist() {
	p := b.allowlistPath()
	if p == "" {
		return
	}
	raw, err := os.ReadFile(p)
	if err != nil {
		return
	}
	var list []string
	if err := json.Unmarshal(raw, &list); err != nil {
		return
	}
	b.mu.Lock()
	for _, d := range list {
		if norm := normalizeDomain(d); norm != "" {
			b.allowlist[norm] = struct{}{}
		}
	}
	b.mu.Unlock()
}

func (b *Blocker) saveAllowlist() {
	p := b.allowlistPath()
	if p == "" {
		return
	}
	_ = os.MkdirAll(b.cacheDir, 0o755)
	list := b.AllowedDomains()
	data, err := json.MarshalIndent(list, "", "  ")
	if err != nil {
		return
	}
	tmp := p + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err == nil {
		_ = os.Rename(tmp, p)
	}
}

func normalizeDomain(raw string) string {
	s := strings.TrimSpace(strings.ToLower(raw))
	if s == "" {
		return ""
	}
	if strings.Contains(s, "://") {
		if u, err := url.Parse(s); err == nil && u.Hostname() != "" {
			s = strings.ToLower(u.Hostname())
		}
	}
	s = strings.TrimPrefix(s, "*.")
	s = strings.TrimPrefix(s, "www.")
	s = strings.TrimSuffix(s, ".")
	if idx := strings.IndexByte(s, '/'); idx != -1 {
		s = s[:idx]
	}
	if idx := strings.IndexByte(s, ':'); idx != -1 {
		s = s[:idx]
	}
	if s == "" || s == "localhost" || s == "0.0.0.0" || s == "local" {
		return ""
	}
	return s
}

func downloadFile(ctx context.Context, srcURL, dest string) error {
	client := &http.Client{Timeout: 25 * time.Second}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, srcURL, nil)
	if err != nil {
		return err
	}
	resp, err := client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return io.ErrUnexpectedEOF
	}

	tmp := dest + ".tmp"
	f, err := os.Create(tmp)
	if err != nil {
		return err
	}
	if _, err := io.Copy(f, io.LimitReader(resp.Body, 24*1024*1024)); err != nil {
		f.Close()
		_ = os.Remove(tmp)
		return err
	}
	if err := f.Close(); err != nil {
		_ = os.Remove(tmp)
		return err
	}
	return os.Rename(tmp, dest)
}

// parseBlocklistFile parses both hosts format (`0.0.0.0 domain.com`) and OISD domainswild2 format (`*.domain.com` / `domain.com`).
func parseBlocklistFile(path string, out map[string]struct{}) (int, error) {
	f, err := os.Open(path)
	if err != nil {
		return 0, err
	}
	defer f.Close()

	added := 0
	scanner := bufio.NewScanner(f)
	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if line == "" || strings.HasPrefix(line, "#") || strings.HasPrefix(line, "!") {
			continue
		}
		if idx := strings.IndexByte(line, '#'); idx != -1 {
			line = strings.TrimSpace(line[:idx])
		}
		fields := strings.Fields(line)
		var domain string
		if len(fields) >= 2 && (fields[0] == "0.0.0.0" || fields[0] == "127.0.0.1") {
			domain = fields[1]
		} else if len(fields) == 1 {
			domain = fields[0]
		} else {
			continue
		}
		domain = strings.ToLower(strings.TrimPrefix(strings.TrimSuffix(domain, "."), "*."))
		if domain == "" || domain == "localhost" || domain == "0.0.0.0" || domain == "local" || !strings.Contains(domain, ".") {
			continue
		}
		out[domain] = struct{}{}
		added++
	}
	return added, scanner.Err()
}
