package adblock

import (
	"bufio"
	"io"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"
)

// Blocker provides fast O(1) domain and subdomain lookup for network-level ad blocking.
type Blocker struct {
	mu      sync.RWMutex
	domains map[string]struct{}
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

// New creates a Blocker preloaded with the curated embedded ad/tracker domain list.
func New() *Blocker {
	m := make(map[string]struct{}, len(defaultBlockedDomains)*2)
	for _, d := range defaultBlockedDomains {
		m[strings.ToLower(strings.TrimSpace(d))] = struct{}{}
	}
	return &Blocker{domains: m}
}

// Count returns the number of loaded blocked domains.
func (b *Blocker) Count() int {
	b.mu.RLock()
	defer b.mu.RUnlock()
	return len(b.domains)
}

// IsBlocked returns true if host or any of its parent domains is in the blocklist.
func (b *Blocker) IsBlocked(host string) bool {
	h := strings.ToLower(strings.TrimSpace(host))
	h = strings.TrimSuffix(h, ".")
	if h == "" || h == "localhost" || h == "127.0.0.1" || h == "::1" {
		return false
	}

	b.mu.RLock()
	defer b.mu.RUnlock()

	if _, ok := b.domains[h]; ok {
		return true
	}

	// Walk parent domains (e.g., sub.ads.example.com -> ads.example.com -> example.com)
	for {
		idx := strings.IndexByte(h, '.')
		if idx == -1 || idx == len(h)-1 {
			break
		}
		h = h[idx+1:]
		if _, ok := b.domains[h]; ok {
			return true
		}
	}
	return false
}

// LoadOrRefreshExternalAsync loads cached StevenBlack hosts if available, and
// refreshes asynchronously if the cache is missing or older than 24 hours.
func (b *Blocker) LoadOrRefreshExternalAsync() {
	go func() {
		cachePath := getCachePath()
		if cachePath == "" {
			return
		}

		needDownload := true
		if info, err := os.Stat(cachePath); err == nil {
			if err := b.loadHostsFile(cachePath); err == nil {
				log.Printf("[adblock] loaded cached blocklist (%d domains total)", b.Count())
			}
			if time.Since(info.ModTime()) < 24*time.Hour {
				needDownload = false
			}
		}

		if needDownload {
			if err := b.downloadStevenBlack(cachePath); err != nil {
				log.Printf("[adblock] background blocklist update skipped: %v", err)
				return
			}
			if err := b.loadHostsFile(cachePath); err == nil {
				log.Printf("[adblock] refreshed StevenBlack blocklist (%d domains total)", b.Count())
			}
		}
	}()
}

func getCachePath() string {
	dir, err := os.UserCacheDir()
	if err != nil {
		return ""
	}
	appDir := filepath.Join(dir, "serna-browser")
	_ = os.MkdirAll(appDir, 0o755)
	return filepath.Join(appDir, "stevenblack-hosts.txt")
}

func (b *Blocker) downloadStevenBlack(dest string) error {
	client := &http.Client{Timeout: 20 * time.Second}
	resp, err := client.Get("https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts")
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil
	}

	tmp := dest + ".tmp"
	f, err := os.Create(tmp)
	if err != nil {
		return err
	}
	if _, err := io.Copy(f, io.LimitReader(resp.Body, 16*1024*1024)); err != nil {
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

func (b *Blocker) loadHostsFile(path string) error {
	f, err := os.Open(path)
	if err != nil {
		return err
	}
	defer f.Close()

	parsed := make([]string, 0, 50000)
	scanner := bufio.NewScanner(f)
	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		if idx := strings.IndexByte(line, '#'); idx != -1 {
			line = strings.TrimSpace(line[:idx])
		}
		fields := strings.Fields(line)
		if len(fields) < 2 {
			continue
		}
		if fields[0] != "0.0.0.0" && fields[0] != "127.0.0.1" {
			continue
		}
		domain := strings.ToLower(strings.TrimSuffix(fields[1], "."))
		if domain == "" || domain == "localhost" || domain == "0.0.0.0" || domain == "local" {
			continue
		}
		parsed = append(parsed, domain)
	}
	if err := scanner.Err(); err != nil {
		return err
	}

	b.mu.Lock()
	for _, d := range parsed {
		b.domains[d] = struct{}{}
	}
	b.mu.Unlock()
	return nil
}
