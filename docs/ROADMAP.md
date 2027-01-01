# Artery roadmap (post-v2) — work split for contributors

v2 shipped the audited correctness/security/transport backlog (see
CHANGELOG.md). This file is the **master plan for what comes next**, split
into two independent tracks so multiple contributors can work **without
stepping on each other**. Read the "Working together" section first.

---

## Working together without breaking each other

### File ownership (the one rule)

Every file in `src/` has ONE owner track. You only edit files your track
owns. Shared files are frozen contracts — changing them requires a sync PR
tagged `contract:` that BOTH tracks review.

| File(s) | Owner | Notes |
|---|---|---|
| `src/sess.blood`, `src/balancer.blood`, `src/dnstransport.blood` | **Track A** | transport/ARQ core |
| `src/client.blood`, `src/server.blood` | **Track A** (structure) + Track B (features, see below) | A owns the event loops; B adds *feature modules* A has wired entry points for |
| `src/wire.blood`, `src/cryptoutil.blood` | **frozen contract** | changes = breaking protocol → `contract:` PR + version bump |
| `src/config.blood` | **frozen contract** | add fields freely, but validation semantics need both tracks' OK |
| `src/socks5.blood`, `src/httpproxy.blood`, `src/log.blood`, `src/scan.blood` | **Track B** | proxy surface + diagnostics |
| `main.blood` | **Track B** | CLI/UX |
| `docs/*.md`, `examples/*` | whoever ships the feature | update in the same PR |

### Branch & PR workflow

1. **Branch naming**: `a/<feature>` for Track A, `b/<feature>` for Track B —
   e.g. `a/doh-transport`, `b/android-termux`.
2. **One feature per branch**, rebased on `main` before opening a PR. Never
   merge your own PR.
3. **Small PRs**: one feature, tests included, docs updated. A PR that touches
   a frozen-contract file must be labeled `contract:` and mentioned in the
   group chat BEFORE the work starts, so the other track plans around it.
4. **The compiler is the referee**: `blood check && blood test && blood lint`
   must pass; CI enforces it on every PR. Because Blood is strict about
   ownership, merge conflicts usually show up as compile errors — fix on your
   branch after rebasing, never "quick patches" on main.
5. **Interfaces over implementations**: when your feature needs something from
   the other track's file, don't reach in — add a small `pub fn` to your own
   file and let the other track wire it. The v2 integration succeeded exactly
   this way (see CHANGELOG).

### Sequencing (agreed priority)

Phase 1 (both tracks, parallel): A1–A3 + B1–B3 below.
Phase 2: the frozen-contract items (A4 DoH needs `contract:` on wire/crypto).
Phase 3: platform (Android/GUI) once Phase 1 stabilizes.

---

## Track A — transports, stealth, throughput (network core)

### A1. Per-resolver congestion polish — P1, S
`src/balancer.blood`, `src/sess.blood`. AIMD is in; add per-resolver windows
instead of one global window (each resolver gets its own cwnd), and BBR-lite
pacing between queries (spread the window's worth of queries over the RTT
instead of bursting). Tests: burst shaping under 30 q/s caps.

### A2. Resolver pool intelligence — P1, M
`src/balancer.blood`, `src/client.blood`. Persist the scanner's results
(`resolvers.json`: rtt/tunnel_ok history), score resolvers by measured
throughput (not just RTT), auto-refresh from the background re-scan, and
support DNS-over-TCP to port 5353 resolvers. Tests with the balancer's fake
clock.

### A3. Robustness fuzzing — P1, M
Property tests for `b32`, `dnsmsg`, `sess` (random truncation/mutation must
never panic; AEAD-open failures must stay silent). Blood's `blood test
--seeds` supports randomized runs.

### A4. DoH / DoT transports — P0 for worst-case filtering, L, `contract:`
The single biggest win under TLS-aware filtering: tunnel DNS over HTTPS/443
through a CDN-fronted hostname so the traffic looks like ordinary HTTPS.
Needs: TLS client in Blood (`pkg/tls` in the ecosystem or a std addition),
x25519+HKDF key share, uTLS-style fingerprint mimicry if available. **This is
a breaking protocol addition → `contract:` PR**: new resolver schemes
`https://…`, a DoH relay config on the server (reverse proxy → the artery NS
must still be reachable as authoritative). Reference: VayDNS's DoH/DoT
implementation. Do NOT start before A1–A2 land.

### A5. Fragmentation/pacing extras — P2, M
Query splitting across label boundaries to dodge per-query length caps, EDNS
padding records (RFC 8467 style) when transports allow them, TTL exploitation
(cached negative answers to reduce query counts during scan/keepalive).

### A6. Multipath aggregation v2 — P2, M
`mode: aggregate` currently splits the window; extend it to split a SINGLE
stream's bytes across resolvers with per-resolver RTT-aware scheduling (the
mirror-dedup machinery is already there).

## Track B — product, platform, onboarding (user surface)

### B1. Android experience — P0, M→L
Phase 1 (now): arm64 Termux instructions with a ready `install-termux.sh`,
plus a one-command `artery share --qr`-free QR path via any QR site of the
config URL. Phase 2: a minimal APK wrapping the binary with VPNService +
SOCKS (study SlipNet's client and SocksDroid; keep artery's binary the engine
so the APK stays thin).

### B2. GUI/dashboard — P1, M
Phase 1: `--hud` upgrades (per-resolver sparkline, throughput graph, recent
events ring) using the status data already exposed by
`client.status_text`/`hud_line`. Phase 2: a small desktop tray app (Tauri or
native) that spawns/manages the client; configs live in `~/.artery/`.

### B3. Onboarding to zero — P1, M
`artery setup` interactive wizard (domain → key → scan → write config →
systemd unit printout), `install-server.sh` hardening (idempotent, unattended
mode), and a `docs/GUIDE-FA.md` illustrated Persian quick start for
non-technical users (screenshots of Termux + Firefox proxy settings).

### B4. Split tunneling + DNS server mode — P1, L
Client-side rules (`rules.json`: DOMAIN-SUFFIX/IP-CIDR → direct|tunnel,
mihomo-style) enforced in the SOCKS/HTTP listeners, plus
`--dns-listen 127.0.0.1:5353` answering A/AAAA through the tunnel. Needs a
`contract:` touch on `client.blood` (Track A co-review).

### B5. i18n — P2, M
Persian/English CLI strings (`src/i18n.blood`), `--lang fa`, and keeping
README.fa.md + DEPLOY.fa.md synced with every user-facing change.

### B6. Server admin surface — P2, M
`artery admin` local control socket: live sessions, per-PSK stats, hot add/
remove PSKs, graceful reload (SIGHUP). Needs a `contract:` touch on
`server.blood`.

---

## Ideas parked (revisit when the above lands)

- **QUIC-based downlink** (Slipstream-style) for multipath congestion quality.
- **Tor/Snowflake bootstrap channel**: fetch `artery://` configs over Tor
  bridges when even DNS is dead (client-side fetch only; never tunnel through
  untrusted exits).
- **Free-infrastructure recipes** (verified 2027-01): eu.org / DigitalPlat
  free domains → Cloudflare free DNS (parent zone) → Oracle Cloud Always Free
  VPS (A1 halved to 2 OCPU/12 GB in June 2026; watch idle reclamation) →
  GitHub Releases for binaries → Cloudflare Worker on YOUR own domain for
  signed config bootstrap (`workers.dev` is commonly blocked; custom domains
  survive). UptimeRobot free UDP monitor + healthchecks.io dead-man switch.
- **Reproducible builds**: pinned toolchain + `SOURCE_DATE_EPOCH` so release
  hashes are rebuildable (needed before signatures mean much).
- **Interop test vectors**: canned HELLO/HELLO_ACK/DATA/ACK byte fixtures with
  a fixed PSK/cid so a second implementation can be tested offline.
