# DoH / DoT resolvers (roadmap A4)

Ordinary tunnel traffic rides inside DNS queries to a recursive resolver.
When a hostile network blocks, throttles or redirects port 53 (UDP and TCP),
the tunnel dies with it — even though the VPS itself is reachable. The DoH
and DoT transports move those DNS queries **inside TLS 1.2/1.3 sessions to
major public resolvers**, so a network that only lets HTTPS through still
lets the tunnel bootstrap.

## Resolver entries

```json
{
  "domain": "t.yourdomain.com",
  "psk": "<base64>",
  "resolvers": [
    "https://cloudflare-dns.com/dns-query",
    "https://dns.google/dns-query",
    "https://1.1.1.1",
    "tls://9.9.9.9",
    "tls://dns.quad9.net:853",
    "1.1.1.1"
  ]
}
```

- `https://host[:port][/path]` — DNS-over-HTTPS (RFC 8484). Default port 443,
  default path `/dns-query`.
- `tls://host[:port]` — DNS-over-TLS (RFC 7858/7766). Default port 853.
- Bare `ip[:port]`, `udp://`, `tcp://` entries keep working; mixing TLS and
  plain resolvers in one pool is fine and is the recommended setup (failover
  can still cross from HTTPS-only networks to UDP networks).

Behavior:

- Hostnames are resolved **once at startup** through the system resolver; the
  TCP connect goes to the resolved IP while **SNI and the Host header keep
  the hostname** (certificate validation must survive lying DNS answers).
- The OS trust store is loaded once (`/etc/ssl/certs/ca-certificates.crt`,
  `/etc/pki/tls/certs/ca-bundle.crt`, `/etc/ssl/cert.pem`, `$SSL_CERT_FILE`).
  If a TLS resolver is configured and no bundle loads, the client **refuses
  to start** — it never silently downgrades to plain DNS.
- One TLS exchange per connection: the client opens a TLS session, sends one
  query (DoH: `GET /dns-query?dns=<base64url>` with `Connection: close`; DoT:
  RFC 7766 length-prefixed query), dispatches the reply through the same
  scoring/decryption path as UDP, and closes. The handshake is non-blocking
  and driven from the event loop; a stalled handshake or reply is reaped
  after 5 s and the resolver is struck so the pool rotates.
- Requires the `tls.awslc` backend (AWS-LC, statically linked). The binary
  must be built natively; the pure-VM test engine cannot execute FFI.

## Scanner verification (O-04)

`artery scan` and `artery check` verify `https://` / `tls://` entries over
their real transports, not just UDP:

- **DoH** entries get an RFC 8484 `GET /dns-query?dns=…` probe (request built
  by the same `dotransport.build_request` the client uses; replies are
  Content-Length bounded, or read-to-end for close-delimited responses).
- **DoT** entries get an RFC 7766 length-prefixed probe over TLS.
- Both run the same two-stage pipeline as the UDP path: a plain TXT probe
  (rcode + RTT prove the resolver forwards to your NS), then the encrypted
  probe HELLO whose verified, timestamp-echoing HELLO_ACK proves the tunnel
  path end-to-end. The per-resolver `max_query` binary search stays UDP-only
  (the tunnel uplink budget is set by config/domain, not by TLS — TLS rows
  show `0` there).
- Rows are tagged with a `transport` field (`udp` / `dot` / `doh`) in the
  table, `--csv` output, and `resolvers.json`; TLS rows keep the config entry
  verbatim, so `--save` history seeds the client balancer for TLS resolvers
  too (pre-O-04 history files keep parsing — the field defaults to `udp`).
- TLS probing requires a CA bundle (`ca-certificates` or `$SSL_CERT_FILE`);
  without one, TLS entries are reported unverified rather than silently
  judged. TLS exchanges are blocking (the scanner is sequential by design)
  and each probe exchange opens one fresh TLS session.

## What this buys — and what it does not

**Buys:**
- Survival on networks where UDP/53 and TCP/53 are blackholed, throttled, or
  NXDOMAIN-hijacked, but HTTPS passes (captive portals, hotel/airport Wi-Fi,
  ISP-level DNS blocking).
- Confidentiality and integrity of the DNS exchange itself (no plaintext
  QNAME sniffing, no on-path query injection against the resolver leg).

**Does not buy (be honest with yourself):**
- **TLS fingerprinting.** The ClientHello comes from AWS-LC as configured by
  this early Blood binding — it is a *library* fingerprint, not a browser
  fingerprint. There is no uTLS-style mimicry in Blood's TLS stack, so a
  censor doing JA3-style matching of ClientHello against "known tool" profiles
  can single these connections out.
- **SNI is plaintext.** `cloudflare-dns.com` in the ClientHello tells any
  on-path observer which resolver you are using; a censor that blocks SNI for
  known DoH providers (a common national-firewall behavior) still defeats
  this transport.
- **No ECH.** Encrypted ClientHello is not available through this stack.
- **DoH over HTTP/1.1** (ALPN `http/1.1`), not HTTP/2 — one more visible
  protocol trait, traded for a much smaller implementation.
- The resolver sees your tunnel queries exactly as any recursive resolver
  would (that is inherent to using public resolvers).

For networks that block by SNI or TLS fingerprint, the plain UDP/53 entries
(or a DoT endpoint on a non-standard port you control) remain the fallback —
that is why the pool still mixes transports.

## Binary wiring note (integrator)

`tls.Tls` has no default layer and Blood helpers cannot create layer scopes,
so the one place TLS can be provided is the program root. `main.blood`'s
`client` dispatch needs exactly this shape (client.blood already carries the
`needs { tls.Tls }` chain):

```blood
if cmd == "client" {
    provide { tls.awslc.Sys, tls.awslc.Live } {
        return client_cmd(args.slice(1, args.len()))?
    }
}
```

plus `needs { tls.Tls }` on `client_cmd` (and `tls.awslc` is already a
declared `allow_ffi` dep). A single provide scope is required — not nested
per-call blocks — because `tls.awslc.Live` owns TLS connection handles in
per-scope SlotMaps that are freed on scope exit.

## Smoke test

`scripts/doh_smoke.blood` exercises the live path (trust store → TLS 1.3
handshake → DoH GET → DoT framed query) outside the tunnel binary:

```sh
export PATH="$HOME/.blood/bin:$PATH"
blood run scripts/doh_smoke.blood
```

Expected output: `DoH OK rcode=0 ...` against `https://cloudflare-dns.com`
and `DoT OK rcode=0 ...` against `1.1.1.1:853` (exit code 0). The script is
NOT wired into CI (`blood test`) — it performs real network I/O and needs the
`tls` / `tls.io` / `tls.awslc` deps plus Clang for the FFI backend, so it is
run manually. Manual checks without the script:

```sh
curl -sS -H 'accept: application/dns-message' \
  'https://cloudflare-dns.com/dns-query?dns=dmFycWmEcQABAQAAAAOAAAABCGV4YW1wbGUDY29tAAABAAE' | xxd | head
kdig +tls-ca @1.1.1.1 example.com A   # if kdig is installed
```
