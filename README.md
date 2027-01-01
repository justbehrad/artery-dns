<div align="center">

# Artery

**A resilient multi-resolver DNS tunnel — carry your traffic inside ordinary
DNS queries when almost nothing else gets through.**

[![ci](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml/badge.svg)](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/justbehrad/artery-dns)](https://github.com/justbehrad/artery-dns/releases)
[![license](https://img.shields.io/github/license/justbehrad/artery-dns)](LICENSE)
![language](https://img.shields.io/badge/language-Blood%200.0.30-8b5cf6)

**English** · [فارسی](README.fa.md)

```
apps ──► SOCKS5 / HTTP proxy ──► artery client ──► recursive resolvers ──► authoritative NS ──► internet
                                        │        (UDP + TCP, multi-path)        (your VPS)
                                        └── failover / roundrobin / mirror / aggregate ──┘
```

*Built for the worst networks: national blackouts, resolver whitelisting,
deep packet inspection — the moments when the only packets still leaving your
machine are DNS queries, and even those only reach a handful of recursive
resolvers.*

</div>

---

## Screenshots

The shipped dashboard — a full-screen terminal GUI written with Blood's own
`pkg/tui` (interactive in Windows Terminal / tmux / Termux; `--snapshot` mode
renders these exact frames headlessly):

| Dashboard | Resolvers |
|---|---|
| ![dashboard](gui/screenshots/tab0.png) | ![resolvers](gui/screenshots/tab1.png) |
| **Rules** | **Logs** |
| ![rules](gui/screenshots/tab2.png) | ![logs](gui/screenshots/tab3.png) |

## Why Artery exists

When a shutdown hits, TLS is often the first thing killed, then QUIC, then
VPNs — but recursive DNS keeps flowing because the network cannot work
without it. Artery rides exactly that surviving artery: it opens SOCKS5 and
HTTP-CONNECT listeners on your machine and carries their traffic, query by
query, through recursive resolvers to an authoritative nameserver you control
on a VPS — then out to the real internet.

It is written in [Blood](https://blood-lang.org), the new systems language
with typed effects and linear ownership: one small static binary, no runtime
dependencies, hardware-accelerated AES, and a compiler that *proves* effects
and ownership — the reason a project this hostile-network-facing can be
audited line by line.

> **Honest expectations.** All DNS tunnels are slow — a few KB/s to a few
> dozen KB/s per resolver in the real world, depending on resolver rate
> limits. Artery is for messaging, DNS, and light browsing when everything
> else is dead — **not for video**. It defeats *availability* attacks; it is
> not anonymity (see [Security](docs/SECURITY.md)).

## Features

| Area | What you get |
|---|---|
| **Transports** | UDP/53 with automatic TCP/53 fallback per resolver, TC-truncation adaptation, **DoH** (RFC 8484) and **DoT** (RFC 7858) via AWS-LC TLS, opt-in decoy **SNI override** (`tls_sni_override`), EDNS0 padding, power-of-two padding, deflate compression |
| **Reliability** | per-stream reassembly, selective ACKs (base + 64-bit mask), AIMD congestion control, fast retransmit, watchdog re-HELLO with in-flight requeueing, implicit re-HELLO after server restart, non-blocking upstream dials on the server |
| **Resolver pool** | `failover` / `roundrobin` / `mirror` / `aggregate` strategies, per-resolver health + throughput scoring, embedded **754-entry Iranian resolver bank** (`blackout`/`whitelist`/`public` presets), end-to-end verified `scan` with per-resolver MTU budget |
| **Product surface** | SOCKS5 (optional auth) + HTTP CONNECT + generated PAC + tunnel DNS forwarder, split tunneling (`rules_file`), `artery://` share links, `setup` wizard, `share`/`import`/`check`/`update`, en/**fa** CLI (`--lang fa`), full-screen TUI dashboard |
| **Trust** | AES-256-GCM + BLAKE2b-KDF per direction per session, cid+seq-bound AEAD, replay watermarks + HELLO freshness, multi-PSK with derived key ids, per-source rate limiting, egress allow/deny filters, byte-exact interop vectors |

New in the current wave (PR #1): live e2e in CI, a seeded parser-fuzz corpus
(2200+ hostile inputs per run, none may trap), expanded wire vectors, the
SNI-override family, a CDN-fronted endpoint recipe
(`examples/cdn/worker.js`), and non-blocking server-side upstream dials.
Full list: [CHANGELOG.md](CHANGELOG.md).

## Install

| Platform | How |
|---|---|
| Linux / macOS / Windows (x86_64) | grab a binary + `SHA256SUMS` from [Releases](https://github.com/justbehrad/artery-dns/releases) |
| Android (Termux) | `sh scripts/install-termux.sh` inside Termux (F-Droid build) |
| VPS server | `sudo sh scripts/install-server.sh` (fail-closed checksum verify, idempotent, `--unattended`/`--dry-run`) or `docker compose up -d` |
| From source | see Quick start below (needs the Blood toolchain + Clang 16+) |

Free domain / VPS / monitoring recipes: [docs/FREE-INFRA.md](docs/FREE-INFRA.md).

## Quick start

### 0 · Build

```sh
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"
git clone https://github.com/justbehrad/artery-dns && cd artery-dns
blood check && blood test          # the full suite must pass
blood build -o artery
```

### 1 · One shared key

```sh
./artery keygen
# psk: TG+eElxbE17DQVuM1+eHxxoQQW11jKKY80X7s3IRYa0
```

### 2 · Server (a VPS with a delegated subdomain)

Point an `A` record at the server and an `NS` record delegating
`t.yourdomain.com` to it, then:

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
```

Full walkthrough (multi-user PSKs, systemd, CDN-fronted endpoint, Docker):
[docs/DEPLOY.md](docs/DEPLOY.md).

### 3 · Client

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53 \
  --socks 127.0.0.1:1080 --hud
```

The client validates everything at startup — if `query_payload` cannot fit
your domain's QNAME budget it tells you the exact maximum instead of serving
a dead tunnel.

### 4 · Scan before you trust a resolver list

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000 --save resolvers.json
```

```
resolver                     rtt   rcode  tunnel  max_query
1.1.1.1:53                    42    3      yes     117
8.8.8.8:53                    38    3      yes     117
```

`tunnel=yes` means the encrypted tunnel path through that resolver was
verified end-to-end (timestamp-echo freshness — replay-proof). `--save`
feeds the pool's health seed (`history_file`).

### 5 · Use it

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

Point your browser/system proxy at `socks5://127.0.0.1:1080` (or the HTTP
proxy + `/pac` if `http_listen` is on). The TUI dashboard opens with
`blood run` inside [`gui/prototype`](gui/) — or `--hud` for the one-line
status in scripts.

### Android (Termux)

```sh
sh scripts/install-termux.sh
cd ~/artery-dns && ./artery client --config client.json --hud
```

Pair with any SOCKS-capable VPN app; keep Termux battery **Unrestricted** and
use `termux-wake-lock`. Persian step-by-step: [docs/GUIDE-FA.md](docs/GUIDE-FA.md).

### Share a config with a friend — `artery://`

```sh
./artery share --config client.json          # artery://<base64url(json)>
./artery share --config client.json --qr     # + OFFLINE rendering instructions
./artery import --link "artery://…" --out client.json
```

The link is the whole bootstrap — `domain`, `psk`, `resolvers`, `mode`,
optional `note` and `tls_sni_override` — URL-safe base64 of a small JSON,
so it survives chat apps verbatim.

> ⚠️ **Never** paste an `artery://` link into a web QR generator or any
> website — the link contains your PSK. `--qr` prints the safe way:
> `qrencode -t ANSIUTF8` locally. Artery ships no QR encoder on purpose.

## GUI

The dashboard above is a separate Blood package ([`gui/prototype`](gui/prototype/))
— zero effect on the engine. The complete platform plan (status contract →
`artery hud` subcommand → Windows tray via Tauri → Android APK via
VPNService + tun2socks, plus the Blood `pkg/ui` pilot) and the full build
handoff spec live in the GUI track:

| Document | What it is |
|---|---|
| [`gui/SPEC-GUI.md`](gui/SPEC-GUI.md) | **the build handoff** — data contracts (`artery://`, `status.json`), every screen, definition of done |
| [`gui/ROADMAP-GUI.md`](gui/ROADMAP-GUI.md) · [فارسی](gui/ROADMAP-GUI.fa.md) | milestones GUI-0…GUI-8 for Windows & Android |
| [`gui/TUTORIAL-GUI.fa.md`](gui/TUTORIAL-GUI.fa.md) | Persian tutorial: install, build, run, architecture |

## Configuration

Everything is JSON + CLI overrides; annotated files live in
[`examples/`](examples/). The most-used keys:

| key | default | meaning |
|---|---|---|
| `socks_listen` / `http_listen` | `127.0.0.1:1080` / off | local proxies (HTTP also serves `/pac`) |
| `domain` / `psk` / `psks` | – | tunnel subdomain + shared key(s) |
| `resolvers` | – | `ip`, `ip:port`, `udp://`, `tcp://`, `tls://`, `https://` entries |
| `mode` | `failover` | `failover` / `roundrobin` / `mirror` / `aggregate` |
| `query_payload` / `down_payload` | `110` / `1100` | per-query budgets (validated exactly) |
| `rules_file` | empty | split-tunnel rules (DOMAIN-SUFFIX / IP-CIDR → direct\|tunnel) |
| `dns_listen` / `dns_forward` | off / `1.1.1.1:53` | local DNS answered through the tunnel |
| `pacing` / `pad_pow2` / `edns_pad` | on / on / off | stealth shaping |
| `dial_timeout_ms` | `4000` | non-blocking dial deadline (server) |
| `tls_sni_override` | empty | decoy SNI for `tls://`/`https://` resolvers (opt-in) |
| `max_qps_per_src` | `20` | per-source token bucket (server) |
| `lang` | `en` | CLI strings: `en` / `fa` |

Annotated full config: [`examples/client.json`](examples/client.json) ·
wire format: [docs/PROTOCOL.md](docs/PROTOCOL.md).

## How it survives

- **One dead resolver never kills the tunnel** — per-resolver outstanding
  tracking, watchdog re-HELLO with requeueing, the pool never degenerates to
  "send nowhere".
- **A server restart heals itself** — unknown-session datagrams recreate the
  session and answer HELLO_ACK in one round trip.
- **Rate limits are respected, not fought** — AIMD window, poll backoff,
  token buckets; `roundrobin`/`aggregate` spread the load.
- **Truncation is a signal** — TC replies strike the resolver and halve the
  downlink hint instead of stalling.
- **Replay is bounded; forged answers die on the AEAD tag** — hijacked
  resolvers get NXDOMAIN, never a crash.

Design notes: [docs/PROTOCOL.md](docs/PROTOCOL.md) · comparison with the
tools that inspired it: [docs/COMPARISON.md](docs/COMPARISON.md) · top
failure fixes: [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Repository layout

```
main.blood            CLI: keygen / server / client / scan / check / share / import / setup / update
src/                  engine: wire, cryptoutil, sess (ARQ), balancer, transports, proxies, scan, config, i18n, hud, dialq
gui/                  GUI track: build spec, roadmap (en+fa), pkg/tui dashboard prototype, screenshots, tutorial
audit/                independent audit passes (second-pass N-findings)
docs/                 deploy, protocol, security, troubleshooting, plans, Persian guides
tests/e2e/            real-pipeline end-to-end harness (runs in CI)
scripts/              install-server.sh, install-termux.sh, doh_smoke.blood
examples/             annotated configs + CDN worker recipe
```

## Documentation map

| Doc | Purpose |
|---|---|
| [docs/DEPLOY.md](docs/DEPLOY.md) · [فارسی](docs/DEPLOY.fa.md) | server + client walkthrough |
| [docs/GUIDE-FA.md](docs/GUIDE-FA.md) | راهنمای گام‌به‌گام فارسی |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | wire format + interop vectors |
| [docs/HYBRID-TRANSPORTS.md](docs/HYBRID-TRANSPORTS.md) | SNI family, CDN fronting, acceptance checklist |
| [docs/DOH.md](docs/DOH.md) | DoH/DoT fingerprints, honest limits |
| [docs/SECURITY.md](docs/SECURITY.md) | threat model, secrets handling |
| [docs/PLAN-WINDOWS.md](docs/PLAN-WINDOWS.md) / [docs/PLAN-ANDROID.md](docs/PLAN-ANDROID.md) | platform work packages |
| [docs/ROADMAP.md](docs/ROADMAP.md) | engine roadmap (tracks C/D/E) |
| [docs/AUDIT.md](docs/AUDIT.md) + [audit/](audit/) | audits (fixed A-xx, open O-xx, second-pass N-xx) |
| [CHANGELOG.md](CHANGELOG.md) | release notes |
| [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) | toolchain loop, lint policy, PR checklist |

## Audits

Artery is audited in passes and every fix ships with a regression test:

- [`docs/AUDIT.md`](docs/AUDIT.md) — first pass (v2.1.0): fixed A-01…A-13,
  open O-01…O-13.
- [`audit/AUDIT-SECOND-PASS-2027-01-02.md`](audit/AUDIT-SECOND-PASS-2027-01-02.md)
  — independent second pass: re-verified four O-items, added 25 new findings
  (N-01…N-25) with a recommended fix order. O-01/O-07/O-08 are already fixed
  (wave PR #1); verify remaining N-item overlap before each fix.
- The crypto stack (std.crypto AES-256-GCM + BLAKE2b, AWS-LC TLS) is
  library-quality but **unaudited** — see [docs/SECURITY.md](docs/SECURITY.md).

## Contributing

Read [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) and
[`AGENTS.md`](AGENTS.md): `blood check && blood lint && blood test
--engine vm` green per PR, a regression test for every fix, wire changes
land with PROTOCOL.md in the same commit, lint warnings are release
blockers. GUI work starts from [`gui/SPEC-GUI.md`](gui/SPEC-GUI.md).

## License

MIT — see [LICENSE](LICENSE). Use responsibly and in accordance with your
local laws; this is a tool for reaching the open internet when it is being
withheld.
