package adblock

import (
	"os"
	"path/filepath"
	"testing"
)

func TestParseHostsAndOISDFormats(t *testing.T) {
	dir := t.TempDir()
	hostsFile := filepath.Join(dir, "stevenblack-hosts.txt")
	oisdFile := filepath.Join(dir, "oisd-small-domains.txt")

	_ = os.WriteFile(hostsFile, []byte("# comment\n0.0.0.0 tracker.example.com\n127.0.0.1 ad.example.net\n"), 0o600)
	_ = os.WriteFile(oisdFile, []byte("# OISD\n*.telemetry.oisd-test.org\npixel.oisd-test.net\n"), 0o600)

	b := NewWithDir(dir)
	b.rebuildFromCachedFiles()

	if !b.IsBlocked("sub.tracker.example.com") {
		t.Fatal("expected StevenBlack domain subdomain to be blocked")
	}
	if !b.IsBlocked("deep.telemetry.oisd-test.org") {
		t.Fatal("expected OISD wildcard domain subdomain to be blocked")
	}
	if !b.IsBlocked("pixel.oisd-test.net") {
		t.Fatal("expected OISD bare domain to be blocked")
	}
}

func TestPerSiteAllowlistAndPersistence(t *testing.T) {
	dir := t.TempDir()
	b := NewWithDir(dir)

	if !b.IsBlocked("pubads.g.doubleclick.net") {
		t.Fatal("expected doubleclick.net to be blocked initially")
	}

	b.AllowDomain("https://www.doubleclick.net/some/path")
	if b.IsBlocked("pubads.g.doubleclick.net") {
		t.Fatal("expected allowlisted domain and its subdomains to bypass blocklist")
	}
	if !b.IsBlocked("ads.tiktok.com") {
		t.Fatal("expected unrelated ad domains to remain blocked")
	}

	// Reload from disk and verify persistence
	b2 := NewWithDir(dir)
	if b2.IsBlocked("pubads.g.doubleclick.net") {
		t.Fatal("expected allowlist to persist across restarts")
	}

	b2.RemoveAllowedDomain("doubleclick.net")
	if !b2.IsBlocked("pubads.g.doubleclick.net") {
		t.Fatal("expected domain to be blocked again after removing from allowlist")
	}
}
