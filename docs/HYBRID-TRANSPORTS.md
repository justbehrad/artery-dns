# Hybrid transports & anti-blocking playbook (design + recipes)

**Audience:** the contributor continuing this work. This file is the
contract for every "combined/hybrid" anti-blocking feature: what it is, how
it must behave, and what is already true in the code vs. what you need to
build.

---

## 0. Two non-negotiable principles

### 0.1 Opt-in ONLY

> **A hybrid method must be configured EXPLICITLY by the user before it is
> ever used. If the user did not opt in, the code path must not exist at
> runtime — not "disabled", not "off by default with retries", absent.**

- Every hybrid knob ships **default-off** and inactive: no extra probes, no
  extra connections, no extra DNS queries, no timing change. A default
  config must produce byte-for-byte the same wire behavior as plain 2.1.
- Rationale: hybrids change what the censor sees and what can fail. A user
  whose plain UDP path works must never inherit new fingerprints, new
  endpoints, or new failure modes from features they never asked for.
- Review rule for every hybrid PR: `git diff` must show zero behavior
  change when the new config keys are absent (enforce with a test:
  "default config produces the same query bytes" against the interop
  vectors).

### 0.2 Additive, never destructive

> **A hybrid failure must degrade to the main method, never replace it.**

- Hybrids are implemented as **additional resolver entries** in the existing
  multi-resolver pool — the pool's per-resolver strikes/cooldown/failover
  (shipped and e2e-tested) provides the degradation for free. A dead hybrid
  is just one struck resolver; the plain entries keep working.
- Never make a hybrid a *mode* that replaces the resolver list. Never
  "fall upward" (retry everything through the hybrid when plain fails is
  fine; silently route plain traffic through the hybrid is not).
- Acceptance test for every hybrid: kill the hybrid endpoint mid-run → the
  e2e harness still passes via the plain resolvers.

---

## 1. The degradation ladder (what the user can mix today)

The resolver pool already accepts heterogeneous entries in ONE list; each is
an independent health-tracked resolver. This is the official way to "combine
methods" — document it as a recipe, e.g.:

```json
"resolvers": [
  "1.1.1.1",                       // L0 plain UDP (the main method)
  "tcp://1.1.1.1:53",              // L1 TCP
  "tcp://dns.google:5353",         // L1 nonstandard port
  "tls://9.9.9.9",                 // L2 DoT   (opt-in by choosing the entry)
  "https://cloudflare-dns.com/dns-query"  // L2 DoH (same)
]
```

Mixed lists work today and `scan` ranks the UDP subset (`scan` for TLS
entries is roadmap O-04). The ladder from the censor's perspective:

| Layer | Transport | Blocked by | Survives |
|---|---|---|---|
| L0 | UDP/53 | port/protocol blocks, throttling | most whitelisting ISPs (forwarding still works) |
| L1 | TCP/53, TCP/5353, TCP/443-as-DNS | TCP DNS blocking | UDP blackouts |
| L2 | DoT/853, DoH/443 | TLS SNI targeting, fingerprinting | UDP+TCP DNS blocks |
| L3 | CDN-fronted DoH (your domain) | requires blocking the whole CDN edge | most national filtering |
| L4 | relay mode (`upstream tcp:host:443` → sshd etc.) | reaching your relay IP | DNS-specific blocks |

**Rule for docs/UI:** always show users the ladder bottom-up; every rung is
an added resolver entry, nothing is ever removed from L0 unless the user
edits the list themselves.

## 2. SNI family (DoH/DoT wrapper hardening) — opt-in config `tls_*`

Key fact that shapes everything here: **the tunnel payload is already
end-to-end AES-256-GCM under a PSK.** The TLS wrapper adds NO
confidentiality we depend on — it exists purely to make the outer packets
look like ordinary HTTPS and pass the censor. That changes the risk calculus
for every trick below: wrapper-level TLS verification is *hardening against
connectivity MITM*, not privacy.

### 2.1 SNI override (`tls_sni_override`, opt-in)

- What: the client sends a ClientHello whose SNI is a *permitted-looking*
  name (or nothing) while dialing the real resolver IP; the DoH `Host:`
  header must match what the real endpoint needs.
- Server side requirement: your own DoH/DoT terminator must serve the cert
  regardless of SNI (nginx `default_server`, or sni-free listener) — write
  this recipe into DEPLOY when the client knob lands.
- Cert checking with an override: if `tls.io` enforces hostname matching,
  plain web-PKI verification cannot coexist with a spoofed SNI. Two
  opt-in flavors, in order of preference:
  1. **`tls_pin`** — verify the server certificate against a pinned DER/SPKI
     (the user ran `artery server`; it prints its cert fingerprint at
     startup). No web-PKI needed, MITM fails the pin. Requires the Blood
     TLS API to expose the peer certificate — **API check first**; if the
     hostname match cannot be disabled, this needs a small upstream TLS
     feature (`verify: pinned | webpki | none`).
  2. **`tls_insecure`** — skip validation entirely. Honest warning in the
     config docs: an active blocker can reset the wrapper (availability
     loss), but cannot read or alter tunnel traffic (PSK AEAD). For
     blackouts this is the right trade; make users type it, never default.
- Default: neither — full web-PKI validation with the real hostname
  (today's behavior).

- **API check 2027-01-02 (Blood 0.0.30, `tls`/`tls.io`/`tls.awslc`) — what
  shipped in 2.2 and what is blocked:**
  - FOUND: `tls.ClientConfig.server_name: tls.ServerName` is caller-built
    (`tls.ServerName.parse` accepts DNS names and IP literals, RFC 9525 §6.1)
    — SNI override is possible. SHIPPED as `tls_sni_override` (see below).
  - BLOCKED: no verify mode (`webpki | pinned | none`) exists —
    `tls.awslc`'s shim hard-wires `SSL_CTX_set_verify(SSL_VERIFY_PEER)` and
    "never turns failed preverify_ok into success"; an empty `TrustStore`
    fails `.Cert UnknownIssuer` (a hard fail, not a skip). `tls_insecure`
    therefore ships as a key that is loudly REFUSED at startup with the
    upstream gap named (an unknown key would otherwise be silently ignored by
    std.json — the exact silent-degrade the repo bans).
  - BLOCKED: the peer certificate/SPKI DER is not exposed anywhere
    (`tls.PeerInfo` = suite/group/scheme/alpn/chain_len/not_after; the backend
    reads chain DERs internally via `conn_chain_cert` but never returns them).
    A SHA-256 pin needs the peer cert at verify time → `tls_pin` NOT shipped.
    (A DER-valued pin WOULD work today via `TrustStore.insert_der` +
    the byte-for-byte pinned-leaf path — but that is not the roadmap's
    fingerprint UX, and there is no server-side TLS yet to pin against, O-05.)
  - BLOCKED: `tls_frag` — the first ClientHello flight is generated inside
    `tls.io.Wire.step_handshake` into `wire.tx`, a PRIVATE buffer drained
    all-or-nothing by `Wire.drain` (`send_from` loop until EAGAIN). No public
    API reads `tx` or bounds a drain; the sans-I/O `tls.TlsHandshake` (which
    would let the caller hold the bytes) belongs to the pure-Blood stack and
    cannot pair with the awslc backend's `tls.Conn`. NOT shipped. Upstream
    need (any one): `Wire.drain_upto(n)` / `Wire.take_tx(n)` partial drain,
    a `Handshake` first-write cap, or backend pairing with the sans-I/O
    stepper.
- Shipped in 2.2: `tls_sni_override` (config + `--tls-sni-override`, default
  empty = off). Behavior: the ClientHello presents the override name (or IP
  literal, which sends NO SNI and verifies via iPAddress SANs) while the dial
  still goes to the real endpoint and the DoH `Host:` header keeps the REAL
  hostname (§2.1). With web-PKI validation the override only works when the
  server's certificate actually covers the override name (e.g. your own
  CDN-fronted domain, §3) — the `override + tls_insecure` pair arrives with
  the upstream verify-mode feature. Honesty notes: the override does not
  change the AWS-LC library fingerprint (§2.3 still applies); a permitted
  name that is ALSO blocked kills the transport exactly like a blocked real
  name — pick a decoy the censor whitelists. Default-off guarantee: with the
  key unset the handshake name is resolved exactly as in 2.1 (IP endpoints
  keep ServerName.Ip4/Ip6 per audit A-08), the override is resolved BEFORE
  any socket is opened (a malformed value strikes the resolver without a
  syscall), and `build_request` has no override input at all.

### 2.2 ClientHello fragmentation (`tls_frag`, opt-in)

- What: split the first TCP segment of the ClientHello so naive DPI cannot
  reassemble the SNI (classic, effective against stateless censors; useless
  against reassembly-capable ones — say so in the docs).
- Where: `dotransport` write path only, when `tls_frag: true` and only for
  the FIRST flight of a connection. Needs the ability to bound the TLS
  record flush — API check in `tls.io` (write first N bytes, force flush);
  if the API cannot flush partial records, implement at the TCP layer by
  writing the ClientHello buffer in two `send` calls before the handshake
  drive (the handshake bytes pass through our socket).
- Status 2027-01-02: NOT shipped — blocked on the tls.io API (see the API
  check block in §2.1: `wire.tx` is private and `Wire.drain` cannot be
  bounded). The config key does not exist in 2.2 so it cannot half-work.

### 2.3 TLS fingerprint mimicry (`tls_fingerprint`, opt-in, hard)

- What today: AWS-LC's ClientHello is a library fingerprint (documented in
  SECURITY.md). Censors that whitelist browser-JA3/JA4 will drop it.
- Options, in order of realism:
  1. ECH when Blood's TLS grows it (kills SNI reading outright — the clean
     endgame; watch upstream).
  2. uTLS-style profile replay: requires low-level control of the
     ClientHello (cipher/extension order + grease) — needs the Blood TLS
     backend to expose it. **Upstream feature request first**; do not
     hand-roll TLS.
  3. Interpose a local masquerading proxy (go aquatic: `hammer`/`mtg`-style
     wrappers) — out of scope for the engine, but document the recipe:
     artery's DoT client → local masquerade wrapper → censor. This keeps the
     engine pure and gives users the option today.
- Default: off; the plain wrapper stays.

### 2.4 ECH / Encrypted ClientHello

- Not available in Blood's TLS today. When upstream lands it, prefer it
  over every 2.x trick above and deprecate `tls_sni_override` docs to
  "legacy".

## 3. CDN-fronted authoritative endpoint (L3) — opt-in `cdn_front`

Goal: the censor must block a whole CDN's edge to kill the tunnel, i.e.
collateral damage they usually avoid. **This is server-side infra, not a
client mode** — the client only ever sees an ordinary `https://` resolver
entry (L2), which is why it cannot break L0.

Recipe (Cloudflare example; any CDN with a Workers-like runtime works):

1. VPS runs `artery server` exactly as today (UDP/53 stays live — L0 is
   untouched).
2. A Worker on **your own domain** (`dns.yourdomain.com`, NOT
   `workers.dev` — commonly blocked) accepts
   `GET/POST /dns-query` (RFC 8484), extracts the DNS wire message, and
   relays it to the VPS over the **DoT/DoH or plain TCP-DNS** path
   (`tcp://vps:5353` works today — the server already speaks RFC 7766 on
   `listen_tcp`).
3. The client config gains ONE extra resolver entry:
   `https://dns.yourdomain.com/dns-query`. That's the whole opt-in.
4. Auth between Worker and VPS: the tunnel itself is PSK-authenticated —
   garbage/foreign queries are answered NXDOMAIN like any resolver traffic,
   so an open Worker relay is bounded (still: add the Worker's
   `max_qps_per_src`-style limit and a shared-secret query param if abuse
   matters).
5. Costs/risks to document honestly: CDN ToS (proxying non-HTTP-origin
   traffic may violate some plans — read them), latency (+1 hop), and the
   day the CDN enforces SNI-based routing (classic domain *fronting* with a
   different Host is DEAD at the big CDNs — do not chase it; fronting your
   OWN domain through the CDN is the supported pattern).
**Status (2027-01-02, roadmap C3): shipped.** The worked recipe is
DEPLOY.md §8 with the relay Worker as `examples/cdn/worker.js`
(RFC 8484 in front, RFC 7766 framed TCP-DNS to `listen_tcp` behind,
`cache-control: no-store` so the CDN never replays stale TXT replies
into the ARQ).

6. Same recipe exists for fronthole-free variants: a small VPS-less relay on
   a censorship-resilient host, Cloudflare Tunnel (cloudflared) to the VPS,
   or an anycast NS provider. Each is "one more https:// entry" to the user.

## 4. Server-side diversity (L4)

- Two VPSes, two delegated subdomains, one client config with both
  `https://`/plain entries — the pool picks whichever lives. Rotation runbook
  in DEPLOY already covers NS delegation moves.
- Relay mode (already implemented, opt-in by config): `--upstream
  tcp:127.0.0.1:22` turns the tunnel into a pure DNS-to-SSH carrier for the
  classic DNSTT-style setup — keep documenting it as the "my VPS IP is
  known/blocked, but a friendly relay's 443 is open" answer.

## 5. What NOT to build (with reasons, so nobody re-litigates)

- **Classic domain fronting** (SNI=a.com, Host=b.com) — killed at the major
  CDNs years ago; they route by SNI now. Front your own domain instead (§3).
- **Hand-rolled TLS** for any of the SNI tricks — the wrapper must be a real
  TLS stack or nothing; a hand-rolled "TLS-ish" hello is a worse
  fingerprint, not a better one.
- **Automatic hybrid escalation** — the client must never silently promote
  itself to L3+ when plain works (fingerprint + consent + failure-surface
  reasons all point the same way). If built someday, it is a user-confirmed
  action in UI, still additive.
- **Tor-only bootstrap** — see ROADMAP "explicitly declined".

## 6. Acceptance checklist for EVERY hybrid PR

1. Default config → byte-identical wire behavior (test against interop
   vectors; assert no new queries/connections).
2. Hybrid off → zero new code paths touched at runtime (review the diff for
   early returns before any new syscall).
3. Hybrid killed mid-session → e2e still 8/8 via plain resolvers.
4. Config keys are named and documented here + in README config table.
5. SECURITY.md gains a paragraph on what the hybrid leaks/risks.
6. `blood check && blood lint && blood test --engine vm` and, for
   client-loop changes, `tests/e2e/e2e.sh`.
