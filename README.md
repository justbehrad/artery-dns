# Artery — a resilient multi-resolver DNS tunnel, written in Blood

**artery v2** carries TCP traffic inside ordinary DNS queries when almost
nothing else gets through. It is built for the worst networks: national
blackouts, resolver whitelisting, deep packet inspection — the moments when
the only packets still leaving your machine are DNS queries, and even those
only reach a handful of recursive resolvers.

It is written in [Blood](https://blood-lang.org) — the new systems language
with typed effects, linear ownership and hardware-accelerated AES — compiles to
a single small native binary, and depends on nothing but libc.

```
SOCKS5/HTTP app ──► artery client ──► recursive resolvers ──► authoritative NS ──► internet
                        │        (UDP+TCP, multi-path)         (your VPS)
                        └── failover / roundrobin / mirror / aggregate ──┘
```

---

## What v2.1 adds over v2.0

The v2 wire protocol is unchanged — 2.0 and 2.1 interoperate (the framing is
now frozen by byte-exact [interop vectors](docs/PROTOCOL.md)). v2.1 is about
surviving more kinds of blocking and finishing the product surface:

- **DoH + DoT transports** — resolver entries `https://host/path` (RFC 8484)
  and `tls://host:853` (RFC 7858). When plain UDP/53 and even TCP/53 DNS are
  blocked but HTTPS passes, the tunnel rides inside ordinary-looking TLS.
  LIVE-verified against public resolvers; honest fingerprint limits in
  [docs/DOH.md](docs/DOH.md).
- **HTTP proxy that actually works + plain-HTTP forward proxying** — v2's
  `http_listen` was never bound; v2.1 serves CONNECT + PAC and absolute-URI
  GET/POST/HEAD.
- **Split tunneling** (`rules_file`) — DOMAIN-SUFFIX / IP-CIDR (v4+v6) rules
  decide tunnel vs local dial per target.
- **Tunnel DNS forwarder** (`dns_listen`) — a local DNS listener answered
  through the tunnel, so apps that ignore proxy settings still resolve.
- **Pacing + throughput-aware pool + scan history** (`pacing`, `history_file`,
  `artery scan --save`) — gentler query patterns, smarter resolver choice.
- **EDNS0 padding** (`edns_pad`), control-band keepalives, decoy-TXT
  hardening, `artery setup` wizard, en/fa CLI (`--lang fa`), upgraded HUD.
- **Real end-to-end testing** — `tests/e2e/e2e.sh` runs the whole tunnel
  locally (client → fake resolver → server → origin) and found four serious
  v2 bugs, including a server startup crash that had shipped undetected.

## What v2 adds over v1

v1 was a working core; v2 makes it survivable and operable. The full rationale
lives in [docs/PROTOCOL.md](docs/PROTOCOL.md) and [CHANGELOG.md](CHANGELOG.md):

- **Correctness rebuild** — the v1 ARQ had three independent bugs that wedged
  uploads (~3.8 KB), dropped lost downlink packets forever, and silently
  destroyed payloads when a QNAME overflowed its budget. v2 rebuilds the
  transport: working ACK processing, real downlink retransmission, exact
  per-domain budget math (validated at startup, never trimmed), sequence
  bands that cannot collide, and EOF that actually closes sockets.
- **Session survival** — watchdog re-HELLO with in-flight requeueing (a
  resolver flap no longer bricks the client), implicit re-HELLO for unknown
  sessions (a server restart heals in one round trip), replay watermarks,
  multi-PSK with derived key ids, per-source rate limiting, egress filters.
- **Hostile-network transports** — DNS-over-TCP/53 with automatic UDP→TCP
  fallback per resolver, TC-truncation adaptation, down_hint negotiation,
  idle-poll backoff with jitter, congestion control (AIMD) that finally honors
  the configured window.
- **Stealth knobs** — power-of-two padding (pad_pow2), optional deflate
  compression, random query ids, case-insensitive QNAME parsing (survives
  resolvers that randomize case).
- **Product surface** — `artery://` share links, `share`/`import`/`check`/
  `update` commands, an HTTP-CONNECT proxy + PAC file next to SOCKS5, optional
  SOCKS auth, `--hud` live status, presets (`--preset stealth|balanced|fast|blackout|whitelist|public` — the
  last three fill the embedded 754-entry Iranian resolver bank when you
  configure no resolvers yourself),
  profiles, a real CLI dashboard of resolver health.

## Features

- **End-to-end verified resolver scanner** (`artery scan`): per-resolver RTT,
  forwarding check with rcode, an encrypted tunnel probe whose freshness is
  proven by a timestamp echo (no clock trust needed), and a binary-searched
  MTU probe that measures the real per-query budget. `https://`/`tls://`
  entries are verified over their real transports (RFC 8484 GET / RFC 7766
  framed DoT) and every row is tagged with its transport in the table, CSV,
  and `resolvers.json`. `--csv` for scripts.
- **Resolver pool with four strategies**: `failover` (watchdog + strikes +
  cooldown, strikes only resolvers actually outstanding), `roundrobin`,
  `mirror` (send to K, first reply wins), `aggregate` (spread the window
  across resolvers for throughput).
- **Reliable transport over DNS**: per-stream reassembly, selective ACKs
  (base + 64-bit mask), AIMD congestion control, fast retransmit on 3 dup
  ACKs, backpressure both directions.
- **Compact wire format**: 10-byte DATA header uplink, raw ciphertext TXT
  downlink with compression-pointer answers.
- **Modern crypto**: AES-256-GCM (hardware accelerated), per-direction keys
  from a 32-byte PSK + random 5-byte session id (BLAKE2b-KDF, version-bound),
  cid+seq-bound AAD, timestamped HELLO against replay.
- **SOCKS5 local proxy** (optional user/pass auth) **plus HTTP CONNECT proxy
  with a generated PAC file** — point any browser or tool at it.
- **Direct upstream mode** — the server dials what the client's app asked for
  (IPv4/IPv6/domain; remote DNS resolution, no leaks), plus fixed
  `tcp:host:port` mode and allow/deny egress lists.
- **Single small static binary** for linux / macOS / Windows / Android(Termux)
  (via CI releases).

> **Honest expectations.** All DNS tunnels are slow — a few KB/s to a few
> dozen KB/s per resolver in the real world, depending on resolver rate
> limits. Artery is for messaging, DNS, and light browsing when everything
> else is dead — not for video.

## GUI for Windows & Android

Artery ships a real, runnable dashboard built with Blood's own terminal UI
toolkit (`pkg/tui`) — the same language as the engine, zero GPU/C
dependencies, runs in Windows Terminal, tmux, and Termux on Android:

![HUD prototype — dashboard tab](gui/screenshots/tab0.png)

```sh
cd gui/prototype && blood check && blood test && blood run   # interactive dashboard
blood run -- --snapshot 0        # headless render (this is how the screenshots are made)
```

Four keyboard-driven tabs — dashboard (tunnel + 120 s throughput ring +
events), resolver health (the `scan --save` shape), split-tunnel rules, and a
log tail — currently on demo data shaped exactly like the engine's HUD path,
until the status contract lands. The full platform plan (status contract →
`artery hud` subcommand → Windows tray via Tauri → Android APK via
VPNService + tun2socks, plus the Blood `pkg/ui` native pilot) lives in
**[gui/ROADMAP-GUI.md](gui/ROADMAP-GUI.md)** (فارسی:
[gui/ROADMAP-GUI.fa.md](gui/ROADMAP-GUI.fa.md)); the Persian step-by-step
tutorial with all screenshots is
**[gui/TUTORIAL-GUI.fa.md](gui/TUTORIAL-GUI.fa.md)**.

## Quick start

### 0. Build (or grab a release binary)

```sh
# install the Blood toolchain (Linux x86_64 / arm64, macOS arm64)
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"

git clone https://github.com/justbehrad/artery-dns && cd artery-dns
blood check && blood test          # 80+ tests must pass
blood build -o artery
```

Requires Clang 16+ (`sudo apt install clang lld` on Debian/Ubuntu). Release
binaries + SHA256SUMS are attached to GitHub Releases (no binaries are stored
in this repository anymore).

For a VPS, `scripts/install-server.sh` does steps 1–3 for you (fail-closed
checksum verification, idempotent re-runs, `--unattended`/`--version`/
`--dry-run` — the full contract is in [docs/DEPLOY.md](docs/DEPLOY.md)); a
Docker image (`docker compose up -d`) is included as well. Free domain/VPS/
monitoring recipes: [docs/FREE-INFRA.md](docs/FREE-INFRA.md). Don't want to
hand-write configs? `artery setup` asks a few questions (or takes flags with
`--yes`), writes `server.json` + `client.json`, and prints the DNS records, a
systemd unit and the next steps. All CLI messages are localized: pass
`--lang fa` (or set `"lang": "fa"` in client.json) for Persian.

### 1. Generate the shared key (one secret for everything)

```sh
./artery keygen
# psk: TG+eElxbE17DQVuM1+eHxxoQQW11jKKY80X7s3IRYa0
```

### 2. Server (VPS with a delegated subdomain)

Point a subdomain at your server: an `A` record for `ns.yourdomain.com` plus
an `NS` record delegating `t.yourdomain.com` to it. Then:

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
# optional second transport:  --listen-tcp 0.0.0.0:5353
```

or with a config file (see [`examples/server.json`](examples/server.json)):
`sudo ./artery server --config server.json`. Full walkthrough including DNS
records, multi-user PSKs, and systemd in [docs/DEPLOY.md](docs/DEPLOY.md).

### 3. Client

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53 \
  --socks 127.0.0.1:1080
```

The client validates everything at startup — if your `query_payload` cannot
fit the domain's QNAME budget it tells you the exact maximum instead of
serving you a dead tunnel (the v1 failure mode).

### 4. Scan resolvers first (do this before trusting a list)

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000
```

```
resolver                     trans   rtt   rcode  tunnel  max_query
1.1.1.1:53                   udp     42    3      yes     117
8.8.8.8:53                   udp     38    3      yes     117
https://dns.google/dns-query doh     61    3      yes     0
tls://9.9.9.9                dot     55    3      yes     0
```

`tunnel=yes` means the *encrypted tunnel path* through that resolver was
verified end-to-end (timestamp-echo freshness — replay-proof). Keep
`query_payload` at or below the smallest `max_query`. `--csv` for scripts;
`artery check` runs the same probes as a pass/fail self-test.

`https://` and `tls://` entries are probed over their real transports (RFC
8484 GET / RFC 7766 framed DoT, with the same encrypted tunnel probe) —
`max_query` is measured on the UDP path only (the uplink budget is set by
your config/domain, not by TLS), so TLS rows show `0` there. TLS probing
needs a CA bundle (`ca-certificates` or `$SSL_CERT_FILE`); without one, TLS
entries are reported unverified instead of silently downgraded. `--save`
rows carry a `transport` field, and `artery check` verifies TLS entries the
same way.

### 5. Use it

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

Point Firefox/System Proxy at `socks5://127.0.0.1:1080` (or the HTTP proxy /
PAC if you enabled `http_listen`). `--hud` shows live resolver health. For
Android, pair with any SOCKS-capable VPN app (see docs/DEPLOY.md).

### Android quick start (Termux)

```sh
# inside Termux (F-Droid build), after pkg update && pkg upgrade:
sh scripts/install-termux.sh          # deps + toolchain + build + tests
cd ~/artery-dns && ./artery client --config client.json --hud
```

Pair Android apps with the local listeners: SOCKS5 `127.0.0.1:1080`
(SocksDroid / Every Proxy / v2rayNG inbound) or the HTTP proxy
`127.0.0.1:8080`. Keep Termux on battery **Unrestricted** and use
`termux-wake-lock`. Full walkthrough: [docs/DEPLOY.md](docs/DEPLOY.md);
Persian step-by-step: [docs/GUIDE-FA.md](docs/GUIDE-FA.md).

### Share with a friend

```sh
./artery share --config client.json     # prints artery://<base64url>
./artery share --config client.json --qr  # link + local QR-rendering steps
# they run:
./artery import --link artery://... --out client.json   # --out - prints to stdout
```

**Never** paste an `artery://` link into a web QR generator or any website —
the link contains the PSK, so the site would learn your tunnel key. `--qr`
prints the honest way: render it locally with an offline tool such as
`qrencode -t ANSIUTF8 "$(artery share --config client.json)"`. Artery ships
no QR encoder on purpose: an unverified hand-rolled one could silently
corrupt scanned configs in a blackout.

## Configuration

Everything is JSON + CLI overrides. See [`examples/`](examples/) for annotated
files. Key v2 knobs:

| key | default | meaning |
|---|---|---|
| `socks_listen` / `http_listen` | `127.0.0.1:1080` / off | local proxies (HTTP listener also serves `/pac`) |
| `domain` | – | your delegated tunnel subdomain |
| `psk` / `psks` | – | single key / named multi-user key list (server) |
| `resolvers` | – | `ip`, `ip:port`, `udp://…`, `tcp://…`, `tls://…` (DoT), `https://…` (DoH) |
| `mode` | `failover` | `failover` / `roundrobin` / `mirror` / `aggregate` |
| `query_payload` | `110` | uplink plaintext per query (validated vs the domain budget) |
| `down_payload` / `edns_size` | `1100` / `1232` | reply budgets (server honors the client's `down_hint`) |
| `window` / `initial_window` | `32` / `4` | congestion ceiling / slow-start floor |
| `rto_min_ms` / `rto_max_ms` | `300` / `3000` | retransmit timeout clamp |
| `pad_pow2` / `compress` | `true` / `false` | size shaping / deflate payloads |
| `poll_ms` / `idle_poll_ms` / `idle_backoff_max_ms` | `100`/`2000`/`60000` | poll cadence with idle backoff |
| `timeout_ms` | `900` | watchdog: silence → failover, 3 silent rounds → re-HELLO |
| `max_qps_per_src` | `20` | per-source token bucket (server, pre-auth) |
| `allow_targets` / `blocked_targets` | empty | server egress filter (domain suffixes) |
| `scan_interval_ms` | `0` | background e2e re-scan of the resolver pool |
| `history_file` | empty | `resolvers.json` from `scan --save`; seeds pool health |
| `rules_file` | empty | split-tunnel rules (DOMAIN-SUFFIX / IP-CIDR → direct\|tunnel) |
| `dns_listen` / `dns_forward` | off / `1.1.1.1:53` | local DNS answered through the tunnel |
| `edns_pad` / `pacing` | off / on | EDNS0 query padding / RTT-spread sending |
| `lang` | `en` | CLI strings language (`en` \| `fa`) |
| `socks_user` / `socks_pass` | empty | optional SOCKS5 auth |
| `lang` | `en` | CLI messages language: `en` / `fa` (Persian) |
| `log_level` / `hud` | `info` / `false` | quiet/error/info/debug / live status line |

## How it survives (design notes)

- **One dead resolver never kills the tunnel.** Per-resolver outstanding
  tracking means strikes land only on resolvers that were actually used; a
  watchdog with jitter re-HELLOs after silence (requeueing unacked uplink so
  streams survive) and the pool never degenerates to "send nowhere".
- **A server restart heals itself.** An unknown-session datagram that opens
  cleanly recreates the session and answers HELLO_ACK in the same round trip.
- **Rate limits are respected, not fought.** The AIMD window, poll backoff and
  token bucket bound the query rate; `roundrobin`/`aggregate` spread it.
- **Truncation is a signal, not a loss.** TC replies strike the resolver and
  halve the downlink hint instead of stalling.
- **Replay is bounded.** HELLO freshness + per-(key_id, cid) watermark LRU +
  seq-bound AAD; a captured HELLO is useless after 120 s or one newer HELLO.
- **Forged answers are rejected.** Every uplink/downlink datagram is an
  AEAD-open with cid+seq-bound AAD; hijacked resolvers fail the tag and are
  answered with NXDOMAIN.

Protocol details: [docs/PROTOCOL.md](docs/PROTOCOL.md).
Comparison with the tools that inspired it: [docs/COMPARISON.md](docs/COMPARISON.md).
Troubleshooting the top failures: [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Repository layout

```
main.blood            CLI: keygen / server / client / scan / check / share / import / update
src/b32.blood         base32 + DNS label helpers
src/dnsmsg.blood      DNS wire codec (TXT + EDNS0, pointers, TC, exact budgets)
src/wire.blood        tunnel packet formats (v2)
src/cryptoutil.blood  PSK → key_id + per-direction keys, AEAD envelope (v2)
src/sess.blood        ARQ: windows, SACK, AIMD, RTO, reassembly, pad/compress
src/balancer.blood    resolver health + failover/rr/mirror/aggregate strategies
src/dnstransport.blood  UDP/TCP transports with auto-fallback
src/socks5.blood      SOCKS5 handshake (+ auth), compact target header
src/httpproxy.blood   HTTP CONNECT + PAC for the optional HTTP listener
src/client.blood      client event loop (proxies + pump + pool + HUD)
src/server.blood      server event loop (UDP+TCP :53, sessions, upstream)
src/scan.blood        resolver scanner (plain / e2e / binary-search MTU; DoT/DoH transport probes)
src/config.blood      config structs, exact budget math, validation, share links
src/setup.blood       `artery setup` wizard (pure plan builder + thin shell)
src/i18n.blood        en/fa CLI string table (`--lang`)
src/log.blood         leveled logging helpers
gui/                  GUI track: roadmap (en+fa), pkg/tui dashboard prototype, screenshots, tutorial
audit/                independent audit passes (second-pass N-findings)
```

## Audits & review passes

- [`docs/AUDIT.md`](docs/AUDIT.md) — the v2.1.0 first-pass audit: fixed
  findings A-01…A-13 and open work items O-01…O-13 with exact pointers.
- [`audit/AUDIT-SECOND-PASS-2027-01-02.md`](audit/AUDIT-SECOND-PASS-2027-01-02.md)
  — an independent second pass at `27672d8`: re-verifies four open findings
  (O-01, O-02, O-07, O-08) with line evidence and adds 25 new findings
  (N-01…N-25 — rate-limit keying, session-cap gating, IPv6 localhost SSRF,
  SOCKS5 auth dead code, utf8_boundary crash families, DoH edge cases, …)
  with severities, suggested fixes, a recommended fix order, and a
  "what is solid" section. Persian TL;DR at the top. Review-only — no code
  touched.

## Threat model & limits

Artery defeats *availability* attacks (shutdowns, resolver blackholing). It is
not anonymity: your VPS sees your traffic, and DNS-tunnel metadata (query
sizes, timing) is observable — the padding and pacing knobs shrink that
surface, they do not erase it. The crypto is std.crypto (AES-256-GCM +
BLAKE2b) — unaudited, like the rest of pre-1.0 Blood. Use it for access, not
for hiding. See [docs/SECURITY.md](docs/SECURITY.md).

## License

MIT — see [LICENSE](LICENSE). Use responsibly and in accordance with your
local laws; this is a tool for reaching the open internet when it is being
withheld.
