package proxy

import (
	"context"
	"log"
	"net"
	"strconv"
	"sync/atomic"
	"time"

	"serna-daemon/internal/adblock"
	"serna-daemon/internal/doh"
	"serna-daemon/internal/dpi"
)

// ConnContext carries per-connection state through the SOCKS5 middleware pipeline.
type ConnContext struct {
	Ctx           context.Context
	Client        net.Conn
	Upstream      net.Conn
	Host          string
	Port          int
	DialAddr      string
	DialAddrs     []string
	ReplySent     bool
	CustomConnect func(dialFn dpi.DialFunc) (net.Conn, error)
	Values        map[string]any
}

// ConnMiddleware wraps connection handling, allowing inspection, rewriting, or short-circuiting.
type ConnMiddleware func(ctx *ConnContext, next func() error) error

// ReplySOCKS5 writes a standard SOCKS5 IPv4-bound reply frame to the client once.
func (c *ConnContext) ReplySOCKS5(code byte) error {
	if c.ReplySent {
		return nil
	}
	c.ReplySent = true
	_, err := c.Client.Write([]byte{0x05, code, 0x00, 0x01, 0, 0, 0, 0, 0, 0})
	return err
}

// TargetAddr returns DialAddr if overridden by a middleware (e.g., DoH), otherwise host:port.
func (c *ConnContext) TargetAddr() string {
	if len(c.DialAddrs) > 0 {
		return c.DialAddrs[0]
	}
	if c.DialAddr != "" {
		return c.DialAddr
	}
	return net.JoinHostPort(c.Host, strconv.Itoa(c.Port))
}

// TargetAddrs returns all candidate upstream addresses (supports multi-IP DoH failover).
func (c *ConnContext) TargetAddrs() []string {
	if len(c.DialAddrs) > 0 {
		return c.DialAddrs
	}
	return []string{c.TargetAddr()}
}

func runMiddlewareChain(ctx *ConnContext, middlewares []ConnMiddleware, terminal func(*ConnContext) error) error {
	var dispatch func(idx int) error
	dispatch = func(idx int) (err error) {
		defer func() {
			if r := recover(); r != nil {
				log.Printf("[pipeline] recovered panic in middleware[%d] for %s:%d: %v", idx, ctx.Host, ctx.Port, r)
				_ = ctx.ReplySOCKS5(0x01)
			}
		}()
		if idx >= len(middlewares) {
			return terminal(ctx)
		}
		if middlewares[idx] == nil {
			return dispatch(idx + 1)
		}
		return middlewares[idx](ctx, func() error {
			return dispatch(idx + 1)
		})
	}
	return dispatch(0)
}

// NewAdblockMiddleware returns a Domain Sinkhole middleware that rejects blocked domains
// with SOCKS5 reply 0x02 (connection not allowed by ruleset) before any upstream dial occurs.
func NewAdblockMiddleware(enabled *atomic.Bool, blocker *adblock.Blocker) ConnMiddleware {
	return func(ctx *ConnContext, next func() error) error {
		if enabled.Load() && blocker != nil && blocker.IsBlocked(ctx.Host) {
			return ctx.ReplySOCKS5(0x02)
		}
		return next()
	}
}

// NewDPIShieldMiddleware returns a DPI circumvention middleware that resolves hostnames
// via the Multi-DoH RFC 8484 pool (strictly fail-closed) and attaches the Adaptive DPI
// connection strategy on HTTPS (port 443).
func NewDPIShieldMiddleware(enabled *atomic.Bool, resolver *doh.Resolver, engine *dpi.Engine) ConnMiddleware {
	return func(ctx *ConnContext, next func() error) error {
		if !enabled.Load() || isLocalhost(ctx.Host) {
			return next()
		}

		if resolver != nil {
			resolveCtx, cancel := context.WithTimeout(ctx.Ctx, 8*time.Second)
			ips, err := resolver.ResolveAll(resolveCtx, ctx.Host)
			cancel()
			if err != nil || len(ips) == 0 {
				// Fail-closed: never fall back to unencrypted ISP DNS when DPI Shield is ON.
				log.Printf("[dpi-mw] fail-closed DoH error for %s: %v", ctx.Host, err)
				return ctx.ReplySOCKS5(0x04)
			}
			portStr := strconv.Itoa(ctx.Port)
			addrs := make([]string, 0, len(ips))
			for _, ip := range ips {
				addrs = append(addrs, net.JoinHostPort(ip, portStr))
			}
			ctx.DialAddrs = addrs
			ctx.DialAddr = addrs[0]
		}

		if ctx.Port == 443 && engine != nil {
			ctx.CustomConnect = func(dialFn dpi.DialFunc) (net.Conn, error) {
				if err := ctx.ReplySOCKS5(0x00); err != nil {
					return nil, err
				}
				return engine.ConnectWithAdaptiveDPI(ctx.Ctx, ctx.Client, ctx.Host, dialFn)
			}
		}

		return next()
	}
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
