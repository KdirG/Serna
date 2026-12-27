package dpi

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"log"
	"net"
	"strings"
	"sync"
	"time"
)

// Profile represents a user-space TCP-level TLS ClientHello DPI circumvention strategy.
type Profile int

const (
	// ProfileAggressiveChunk fragments the ClientHello from the TLS record header into small TCP segments (best for strict ISP DPI).
	ProfileAggressiveChunk Profile = iota
	// ProfileSNISplit splits the TCP stream cleanly inside the parsed SNI hostname.
	ProfileSNISplit
	// ProfileSmallSNIChunks sends up to SNI normally, then fragments the SNI hostname into 2-byte TCP segments.
	ProfileSmallSNIChunks

	profileCount
)

func (p Profile) String() string {
	switch p {
	case ProfileAggressiveChunk:
		return "aggressive-chunk"
	case ProfileSNISplit:
		return "sni-split"
	case ProfileSmallSNIChunks:
		return "small-sni-chunks"
	default:
		return "unknown"
	}
}

type hostState struct {
	profile   Profile
	expiresAt time.Time
}

// Engine implements adaptive per-host DPI circumvention with automatic profile escalation.
type Engine struct {
	mu           sync.RWMutex
	hostProfiles map[string]hostState
	firstByteTTL time.Duration
	cacheTTL     time.Duration
}

func NewEngine() *Engine {
	return &Engine{
		hostProfiles: make(map[string]hostState),
		firstByteTTL: 6 * time.Second,
		cacheTTL:     30 * time.Minute,
	}
}

// LearnedHostsCount returns the number of hosts with a cached non-default or verified DPI profile.
func (e *Engine) LearnedHostsCount() int {
	e.mu.RLock()
	defer e.mu.RUnlock()
	now := time.Now()
	count := 0
	for _, st := range e.hostProfiles {
		if now.Before(st.expiresAt) {
			count++
		}
	}
	return count
}

func (e *Engine) preferredProfile(host string) Profile {
	h := normalizeHost(host)
	e.mu.RLock()
	st, ok := e.hostProfiles[h]
	e.mu.RUnlock()
	if ok && time.Now().Before(st.expiresAt) {
		return st.profile
	}
	return ProfileAggressiveChunk
}

func (e *Engine) rememberProfile(host string, p Profile) {
	h := normalizeHost(host)
	e.mu.Lock()
	e.hostProfiles[h] = hostState{
		profile:   p,
		expiresAt: time.Now().Add(e.cacheTTL),
	}
	e.mu.Unlock()
}

// DialFunc opens a fresh TCP connection to the upstream target.
type DialFunc func(ctx context.Context) (net.Conn, error)

// ConnectWithAdaptiveDPI reads the client's first packet, and if it is a TLS ClientHello,
// applies the host's preferred DPI profile and transparently escalates on immediate RST/EOF/timeout.
func (e *Engine) ConnectWithAdaptiveDPI(
	ctx context.Context,
	client net.Conn,
	host string,
	dialFn DialFunc,
) (net.Conn, error) {
	_ = client.SetReadDeadline(time.Now().Add(5 * time.Second))
	buf := make([]byte, 16384)
	n, err := client.Read(buf)
	_ = client.SetReadDeadline(time.Time{})
	if err != nil {
		return nil, err
	}
	data := buf[:n]

	// Not a TLS ClientHello: dial once and forward directly.
	if !isTLSClientHello(data) {
		upstream, derr := dialFn(ctx)
		if derr != nil {
			return nil, derr
		}
		if _, werr := upstream.Write(data); werr != nil {
			_ = upstream.Close()
			return nil, werr
		}
		return upstream, nil
	}

	startProfile := e.preferredProfile(host)
	var lastErr error

	for attempt := 0; attempt < int(profileCount); attempt++ {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		prof := Profile((int(startProfile) + attempt) % int(profileCount))

		upstream, derr := dialFn(ctx)
		if derr != nil {
			return nil, derr
		}
		if tcpUp, ok := upstream.(*net.TCPConn); ok {
			_ = tcpUp.SetNoDelay(true)
		}

		if werr := WriteWithProfile(upstream, data, prof); werr != nil {
			_ = upstream.Close()
			lastErr = werr
			log.Printf("[dpi] host=%s profile=%s write failed: %v", host, prof, werr)
			continue
		}

		// Probe first response chunk (e.g., TLS ServerHello) to detect instant DPI RST/drop.
		_ = upstream.SetReadDeadline(time.Now().Add(e.firstByteTTL))
		respBuf := make([]byte, 4096)
		rn, rerr := upstream.Read(respBuf)
		_ = upstream.SetReadDeadline(time.Time{})

		if rn > 0 {
			if attempt > 0 || prof != ProfileAggressiveChunk {
				e.rememberProfile(host, prof)
				log.Printf("[dpi] host=%s succeeded with profile=%s", host, prof)
			}
			if _, cwerr := client.Write(respBuf[:rn]); cwerr != nil {
				_ = upstream.Close()
				return nil, cwerr
			}
			return upstream, nil
		}

		_ = upstream.Close()
		if rerr == nil {
			rerr = errors.New("empty response from upstream")
		}
		lastErr = rerr
		nextProf := Profile((int(startProfile) + attempt + 1) % int(profileCount))
		if attempt+1 < int(profileCount) {
			log.Printf("[dpi] host=%s profile=%s failed (%v), escalating -> %s", host, prof, rerr, nextProf)
		}
	}

	return nil, fmt.Errorf("dpi: all profiles failed for %s: %w", host, lastErr)
}

// WriteWithProfile writes a TLS ClientHello payload to upstream using the chosen TCP-level DPI strategy.
func WriteWithProfile(upstream net.Conn, data []byte, prof Profile) error {
	switch prof {
	case ProfileAggressiveChunk:
		n := len(data)
		chunkSizes := []int{2, 3, 4, 5, 8}
		offset := 0
		for _, sz := range chunkSizes {
			if offset >= n {
				break
			}
			end := min(offset+sz, n)
			if _, err := upstream.Write(data[offset:end]); err != nil {
				return err
			}
			offset = end
			time.Sleep(1 * time.Millisecond)
		}
		for offset < n {
			end := min(offset+16, n)
			if _, err := upstream.Write(data[offset:end]); err != nil {
				return err
			}
			offset = end
		}
		return nil

	case ProfileSNISplit:
		splitAt := chooseSNISplitOffset(data)
		if splitAt > 0 && splitAt < len(data) {
			if _, err := upstream.Write(data[:splitAt]); err != nil {
				return err
			}
			time.Sleep(2 * time.Millisecond)
			_, err := upstream.Write(data[splitAt:])
			return err
		}
		_, err := upstream.Write(data)
		return err

	case ProfileSmallSNIChunks:
		if sniStart, sniEnd, ok := ParseClientHelloSNI(data); ok && sniEnd > sniStart+1 {
			if _, err := upstream.Write(data[:sniStart]); err != nil {
				return err
			}
			time.Sleep(2 * time.Millisecond)
			for pos := sniStart; pos < sniEnd; {
				end := min(pos+2, sniEnd)
				if _, err := upstream.Write(data[pos:end]); err != nil {
					return err
				}
				pos = end
				time.Sleep(1 * time.Millisecond)
			}
			if sniEnd < len(data) {
				_, err := upstream.Write(data[sniEnd:])
				return err
			}
			return nil
		}
		return WriteWithProfile(upstream, data, ProfileSNISplit)

	default:
		_, err := upstream.Write(data)
		return err
	}
}

func isTLSClientHello(data []byte) bool {
	return len(data) > 43 && data[0] == 0x16 && data[1] == 0x03 && data[5] == 0x01
}

// chooseSNISplitOffset picks a split point right inside the SNI hostname if present,
// or falls back to byte 7 of the TLS record.
func chooseSNISplitOffset(data []byte) int {
	if sniStart, sniEnd, ok := ParseClientHelloSNI(data); ok && sniEnd > sniStart+1 {
		mid := sniStart + (sniEnd-sniStart)/2
		if mid <= sniStart {
			mid = sniStart + 1
		}
		return mid
	}
	if len(data) > 10 {
		return 7
	}
	return 0
}

// ParseClientHelloSNI locates the [start, end) byte offsets of the SNI hostname inside a TLS ClientHello record.
func ParseClientHelloSNI(data []byte) (int, int, bool) {
	if !isTLSClientHello(data) {
		return 0, 0, false
	}
	recLen := int(binary.BigEndian.Uint16(data[3:5]))
	limit := min(5+recLen, len(data))
	if limit < 44 {
		return 0, 0, false
	}

	// Offset 5: HandshakeType(1) + Length(3) + ClientVersion(2) + Random(32) = 43
	pos := 43

	// SessionID
	if pos+1 > limit {
		return 0, 0, false
	}
	sessLen := int(data[pos])
	pos += 1 + sessLen

	// CipherSuites
	if pos+2 > limit {
		return 0, 0, false
	}
	csLen := int(binary.BigEndian.Uint16(data[pos : pos+2]))
	pos += 2 + csLen

	// CompressionMethods
	if pos+1 > limit {
		return 0, 0, false
	}
	compLen := int(data[pos])
	pos += 1 + compLen

	// Extensions
	if pos+2 > limit {
		return 0, 0, false
	}
	extTotalLen := int(binary.BigEndian.Uint16(data[pos : pos+2]))
	pos += 2
	extEnd := min(pos+extTotalLen, limit)

	for pos+4 <= extEnd {
		extType := binary.BigEndian.Uint16(data[pos : pos+2])
		extLen := int(binary.BigEndian.Uint16(data[pos+2 : pos+4]))
		pos += 4
		if pos+extLen > extEnd {
			return 0, 0, false
		}
		if extType == 0x0000 { // server_name (SNI)
			if extLen < 5 {
				return 0, 0, false
			}
			// ServerNameListLength(2) + NameType(1) + NameLength(2)
			if data[pos+2] != 0x00 {
				return 0, 0, false
			}
			nameLen := int(binary.BigEndian.Uint16(data[pos+3 : pos+5]))
			nameStart := pos + 5
			nameEnd := nameStart + nameLen
			if nameEnd <= pos+extLen {
				return nameStart, nameEnd, true
			}
			return 0, 0, false
		}
		pos += extLen
	}

	return 0, 0, false
}

func normalizeHost(host string) string {
	return strings.TrimSuffix(strings.ToLower(strings.TrimSpace(host)), ".")
}
