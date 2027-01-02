<div align="center">

<img src="gui/pulse/artery.png" width="88" alt="Artery">

# Artery · شاهرگ

**A resilient multi-resolver DNS tunnel, written in [Blood](https://blood-lang.org).**

[![ci](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml/badge.svg)](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/justbehrad/artery-dns)](https://github.com/justbehrad/artery-dns/releases)
[![license](https://img.shields.io/github/license/justbehrad/artery-dns)](LICENSE)
![language](https://img.shields.io/badge/language-Blood%200.0.30-dc142b)

**English** · [فارسی](README.fa.md)

Artery carries TCP traffic from a local SOCKS5 or HTTP proxy to your server through DNS. It can switch between resolvers when a path fails. Only applications configured to use the proxy send traffic through it.

[Download the engine](https://github.com/justbehrad/artery-dns/releases) · [Run the Blood UI preview](gui/pulse/) · [Deployment guide](docs/DEPLOY.md)

<img src="gui/pulse/dashboard.png" width="860" alt="Artery Blood preview showing simulated tunnel activity, throughput and resolver selection">

**Windows UI preview** · The heartbeat, connection controls and traffic graph use simulated data. For a live session, run the client and open `artery hud`.

[Install](#install) · [Quick start](#quick-start) · [The GUI](#the-gui-artery-hud) · [How it works](#how-it-works) · [Security](#security--threat-model) · [Build from source](#build-from-source) · [Reference](#reference)

</div>

```
SOCKS5/HTTP app ──► artery client ──► recursive resolvers ──► authoritative NS ──► internet
                        │   (UDP+TCP+DoT+DoH, multi-path)  (your VPS)
                        └── failover / roundrobin / mirror / aggregate ──┘
```

## Screenshots

<table align="center">
<tr>
<td align="center"><img src="gui/screenshots/tab0.png" width="220" alt="Dashboard"><br><sub>Dashboard — EST badge, live rates, sparkline</sub></td>
<td align="center"><img src="gui/screenshots/tab1.png" width="220" alt="Resolver health"><br><sub>Resolver health — RTT, rcode, tunnel probe, MTU</sub></td>
</tr>
<tr>
<td align="center"><img src="gui/screenshots/tab2.png" width="220" alt="Rules"><br><sub>Split-tunnel rules (read-only view)</sub></td>
<td align="center"><img src="gui/screenshots/tab3.png" width="220" alt="Log tail"><br><sub>Event log — failovers, HELLOs, PSK redacted</sub></td>
</tr>
</table>

The dashboard is the `artery hud` TUI — one binary, runs in Windows
Terminal, Termux, and every desktop terminal. Theme: **arterial red on
near-black** (شاهرگ = artery). Native tray and Android shells are the next
milestones — see [gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md).

---

## Why artery

- **Survives what kills VPNs.** Not one resolver — a *pool* across UDP/53,
  TCP/53, non-standard ports, DoT (853) and DoH (443). Per-resolver health,
  watchdog re-HELLO, replay-proof tunnel probes, congestion control that
  respects resolver rate limits.
- **End-to-end verified, not vibes.** `artery scan` probes each resolver
  *through the encrypted tunnel* with a timestamp echo (replay-proof), finds
  the real per-query MTU, and ranks what actually works on your network.
- **Audited twice, twice over.** A first-pass audit (A-01…A-13) fixed four
  shipped bugs found by a real e2e harness; an independent second pass
  (N-01…N-25) hardened the server and client further — the findings and
  fixes are public in [`audit/`](audit/).
- **A protocol you can reimplement.** The v2 wire format is frozen by
  byte-exact interop vectors (`src/wirevectors.blood`) — an independent
  client can verify framing and crypto offline against
  [docs/PROTOCOL.md](docs/PROTOCOL.md).
- **One small static binary**, nothing but libc. The whole engine —
  crypto (AES-256-GCM + BLAKE2b), ARQ transport, proxies, scanner, TUI — is
  [Blood](https://blood-lang.org), the new typed-effects systems language.

> **Honest expectations.** All DNS tunnels are slow — a few KB/s to a few
> dozen KB/s per resolver, depending on its rate limits. artery is for
> messaging, DNS, and light browsing when everything else is dead — not for
> video. It defeats *availability* attacks, not traffic analysis: query
> sizes and timing are observable; `pad_pow2`, pacing and EDNS0 padding
> shrink that surface, they don't erase it.

---

## Install

Downloads: **[GitHub Releases](https://github.com/justbehrad/artery-dns/releases/latest)**
(linux / macOS / Windows binaries + SHA256SUMS; no binaries are committed to
this repo).

| Platform | Notes |
|---|---|
| **Windows** (10/11) | Run **`artery-windows-setup.exe`** from the release: per-user install (no admin), writes `client.json`, Start-Menu shortcuts, autostart, optional system proxy, uninstaller included — see [installer/windows](installer/windows/README.md). The binaries are unsigned → SmartScreen shows *"Windows protected your PC"* — a known false positive for DNS-tunneling tools, **not malware**. Click **More info → Run anyway**; verify SHA-256 from the release page if unsure. |
| **Linux** | static binary; run directly. Dashboard: `./artery hud --config client.json`. |
| **macOS** | unsigned binary → right-click → **Open** on first launch, or `xattr -d com.apple.quarantine ./artery`. |
| **Android** (Termux) | `sh scripts/install-termux.sh` (deps + toolchain + build + tests), then `./artery client --config client.json --hud`. Pair any SOCKS-capable VPN app; Persian walkthrough: [docs/GUIDE-FA.md](docs/GUIDE-FA.md). |

**Don't want to hand-write configs?** `./artery setup` asks a few questions
(or take flags with `--yes`), writes `server.json` + `client.json`, prints
the DNS records, a systemd unit and the next steps. Everything ships in two
languages: pass `--lang fa` (or `"lang": "fa"`).

**Zero-config starting point:** the Iranian resolver bank
(`examples/resolvers-ir.txt`, 754 entries) and the `--preset
blackout|whitelist|public` presets fill a working resolver list for you —
your own settings are never overwritten (see [docs/RESOLVERS-IR.md](docs/RESOLVERS-IR.md)).

---

## Quick start

### 1. Generate the shared key

```sh
./artery keygen
# psk: TG+eElxbE17DQVuM1+eHxxoQQW11jKKY80X7s3IRYa0
```

### 2. Server (a VPS outside the censored network)

Point a subdomain at your server — one `A` record and one `NS` delegation:

| # | Type | Name | Value | Purpose |
|---|------|------|-------|---------|
| 1 | A  | `ns.yourdomain.com` | `203.0.113.10`  | point a hostname at your server |
| 2 | NS | `t.yourdomain.com`  | `ns.yourdomain.com` | delegate the tunnel subdomain |

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
# optional second transport:  --listen-tcp 0.0.0.0:5353
# optional admin/control surface:  --admin-listen 127.0.0.1:9000 --control-token <16+ chars>
```

or with a config file: `sudo ./artery server --config server.json`
([examples/server.json](examples/server.json)). Idempotent installer with
fail-closed checksum verification: `scripts/install-server.sh`, plus
`scripts/artery-server.sh` for day-to-day management (`status`, `doctor`,
`logs`, `client-config`, `update`, `uninstall`) — full
walkthrough in [docs/DEPLOY.md](docs/DEPLOY.md) (multi-user PSKs, systemd,
Docker, CDN-fronted L3 recipe in §8, free-infra recipes in
[docs/FREE-INFRA.md](docs/FREE-INFRA.md)).

### 3. Client

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53 \
  --socks 127.0.0.1:1080
```

The client validates everything at startup — if your `query_payload` cannot
fit the domain's QNAME budget it tells you the exact maximum instead of
serving you a dead tunnel.

### 4. Scan before you trust a list

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> --resolver-file resolvers.txt --timeout 2000
```

```
resolver                     rtt   rcode  tunnel  max_query
1.1.1.1:53                   42    3      yes     117
tls://9.9.9.9:853            55    0      yes     121
https://dns.quad9.net/dns-query  61  0    yes     121
```

`tunnel=yes` means the *encrypted tunnel path* through that resolver was
verified end-to-end (timestamp echo — replay-proof). `--csv` for scripts;
`--save resolvers.json` seeds the pool and the dashboard; `artery check`
runs the same probes as a pass/fail self-test.

### 5. Use it

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

SOCKS5 (optional auth) + HTTP CONNECT proxy with a generated PAC file; a
local DNS forwarder (`dns_listen`) for apps that ignore proxy settings;
split-tunnel rules (`rules_file`) so domestic sites stay direct.

### Share with a friend

```sh
./artery share --config client.json      # prints artery://<base64url>
./artery share --config client.json --qr # link + offline QR-rendering steps
./artery import --link artery://... --out client.json
```

**Never** paste an `artery://` link into a web QR generator — the link
contains the PSK. `--qr` prints the honest, offline way (`qrencode`).
Artery ships no QR encoder on purpose: an unverified hand-rolled one could
silently corrupt scanned configs in a blackout.

---

## The GUI (artery hud)

`./artery hud --config client.json` — a full-screen, four-tab dashboard in
**arterial red on near-black**: connect-state badge with a pulse, live
up/down rates and sparkline, resolver health (alive/struck, cooldowns),
split-tunnel rules, and an event ring — all fed by the frozen
[status contract](gui/STATUS-CONTRACT.md) the engine writes to
`status_json_path`, with the PSK provably never on screen (a test greps the
rendered frames). Keyboard: `1-4` tabs, `↑↓` select, `r` re-scan, `p` pause,
`q` quit. Keep `--hud` for the one-line status line in scripts/SSH.

Native shells on the roadmap: Windows tray (Tauri 2), Android app
(VPNService + Compose), and a Blood `pkg/ui` pilot — all thin clients of
the same engine. The complete design + build contract lives in
[gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md); the engine keeps running headless
if any GUI dies.

## How it works

Inside DNS. The client seals each payload with AES-256-GCM under a
PSK-derived key (cid+seq-bound AAD, BLAKE2b-KDF, version-bound), wraps it in
ordinary DNS queries (TXT answers come back as the downlink), and an ARQ
layer — selective ACKs, AIMD congestion control, fast retransmit — makes the
lossy, rate-limited channel behave like a stream. The server looks like a
quiet authoritative nameserver answering TXT records; everything that isn't
a valid tunnel datagram gets NXDOMAIN. Protocol, wire bytes, and the interop
vectors that freeze them: [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Security & threat model

- **No telemetry, ever.** The only non-DNS network call is the report-only
  `update` check.
- **The crypto is std.crypto (AES-256-GCM + BLAKE2b) via Blood — unaudited**
  at the library-integration level; TLS is AWS-LC (audited library, wrapper
  only). Use it for access, not for anonymity — your VPS sees your traffic,
  and DNS-tunnel metadata (sizes, timing) is observable.
- **Replay is bounded** (timestamped HELLO + watermark LRU + seq-bound AAD);
  **forged answers fail the tag** and are answered NXDOMAIN.
- **Findings are public.** First pass: [docs/AUDIT.md](docs/AUDIT.md)
  (A-01…A-13, fixed). Second pass:
  [audit/AUDIT-SECOND-PASS-2027-01-02.md](audit/AUDIT-SECOND-PASS-2027-01-02.md)
  (N-01…N-25 — the server-side High items N-01…N-05/N-07 are fixed; the
  client-side items carry a recommended fix order in the doc).
- Full model + honest limits: [docs/SECURITY.md](docs/SECURITY.md).

## Build from source

```sh
curl -fsSL https://blood-lang.org/install.sh | sh   # Blood 0.0.30, pinned
export PATH="$HOME/.blood/bin:$PATH"
git clone https://github.com/justbehrad/artery-dns && cd artery-dns
blood check && blood lint && blood test              # the gate; also in CI
blood build -o artery
bash tests/e2e/e2e.sh ./artery                       # the REAL pipeline, 8 checks
```

Requires Clang 16+ for the native build (`apt install clang lld`). Release
binaries + SHA256SUMS are attached to GitHub Releases; CI builds them
reproducibly (pinned toolchain, committed `package.lock`, `SOURCE_DATE_EPOCH`).

## Reference

| Doc | What's in it |
|---|---|
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | wire format, crypto, interop vectors |
| [docs/DEPLOY.md](docs/DEPLOY.md) / [DEPLOY.fa.md](docs/DEPLOY.fa.md) | server ops, DNS records, CDN-fronted L3, rotation runbook |
| [docs/GUIDE-FA.md](docs/GUIDE-FA.md) | راهنمای گام‌به‌گام فارسی |
| [docs/AGENT-RUNBOOK.fa.md](docs/AGENT-RUNBOOK.fa.md) | راهنمای اجرای کامل برای ایجنت/اپراتور: سرور، DNS، کلاینت، عیب‌یابی |
| [docs/ADMIN.md](docs/ADMIN.md) | loopback control protocol (`stats`, PSK ops) |
| [gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md) | the complete GUI contract for contributors |
| [gui/ROADMAP-GUI.md](gui/ROADMAP-GUI.md) · [فارسی](gui/ROADMAP-GUI.fa.md) | GUI milestones GUI-0…GUI-8 (what shipped, what's next) |
| [gui/STATUS-CONTRACT.md](gui/STATUS-CONTRACT.md) | the frozen status.json v1 schema the GUIs consume |
| [gui/TUTORIAL-GUI.fa.md](gui/TUTORIAL-GUI.fa.md) | آموزش فارسی GUI: نصب، build، اجرا، معماری |
| [docs/HYBRID-TRANSPORTS.md](docs/HYBRID-TRANSPORTS.md) | anti-blocking playbook: SNI family, degradation ladder, CDN fronting |
| [docs/DOH.md](docs/DOH.md) | DoH/DoT transports + honest fingerprint limits |
| [docs/RESOLVERS-IR.md](docs/RESOLVERS-IR.md) | the Iranian resolver bank + presets |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | the top failure modes |
| [docs/COMPARISON.md](docs/COMPARISON.md) | vs the tools that inspired it |
| [docs/SECURITY.md](docs/SECURITY.md) | threat model, reporting |
| [audit/](audit/) | both audit passes, public |

## Credits

Built on the shoulders of the DNS-tunnel community — DNSTT, thefeed, and
years of blackout engineering. Read
[docs/COMPARISON.md](docs/COMPARISON.md) for the honest differences.

## License

MIT — see [LICENSE](LICENSE). Use responsibly and in accordance with your
local laws; this is a tool for reaching the open internet when it is being
withheld.
