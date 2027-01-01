# Artery — a resilient multi-resolver DNS tunnel, written in Blood

**artery** carries TCP traffic inside ordinary DNS queries when almost nothing
else gets through. It is built for the worst networks: national blackouts,
resolver whitelisting, deep packet inspection — the moments when the only
packets still leaving your machine are DNS queries, and even those only reach a
handful of recursive resolvers.

It is written in [Blood](https://blood-lang.org) — the new systems language
with typed effects, linear ownership and hardware-accelerated AES — compiles to
a single small native binary, and depends on nothing but libc.

```
SOCKS5 app ──► artery client ──► recursive resolvers ──► authoritative NS ──► artery server ──► internet
                    │                    (multi-path)            (your VPS)
                    └── failover / round-robin / mirror ──┘
```

---

## Why another DNS tunnel?

| | SlipNet | Slipstream | MasterDnsVPN | VayDNS | **Artery** |
|---|---|---|---|---|---|
| Resolver scanner | ✓ (app) | – | ✓ | ✓ | ✓ CLI, end-to-end probe |
| Multi-resolver failover | partial | ✓ | ✓ | ✓ | ✓ watchdog + strikes + cooldown |
| Mirror mode (send to K resolvers) | partial | ✓ | ✓ | – | ✓ first reply wins |
| Round-robin spread | – | – | ✓ | – | ✓ dodges per-resolver rate limits |
| Header overhead (uplink) | ~25 B | ~15 B | ~5–7 B | ~25 B | **10 B + 4 B seq** |
| MTU probing per resolver | – | – | ✓ | partial | ✓ encrypted PING echo |
| Stateless server probe (no session) | HMAC (Prism) | – | – | – | ✓ probe HELLO + stateless PONG |
| Anti-replay handshake | Noise | TLS | shared-key | Noise | timestamped AEAD HELLO |
| Single static binary | ✗ (app+CLI) | ✓ | ✓ | ✓ | ✓ |
| Implementation language | Go/Kotlin/Rust | C | Go | Go | **Blood** |
| License | AGPL | Apache-2.0 | MIT | CC0 | MIT |

The design borrows the best idea from each tool and adds one thing none of
them do end-to-end: **the scanner verifies the real tunnel path** — an
encrypted, signature-fresh handshake through the resolver, not just "DNS
works". During a blackout that is the difference between *connecting* and
*not connecting*.

## Features

- **End-to-end verified resolver scanner** (`artery scan`): per-resolver RTT,
  forwarding check (NXDOMAIN from your NS), encrypted tunnel probe, and an
  encrypted MTU probe that measures the real per-query budget.
- **Resolver pool with three strategies**:
  - `failover` (default) — best resolver wins; a watchdog strikes silent
    resolvers and rotates after 3 strikes, with cooldown + auto-recovery;
  - `roundrobin` — spread queries across healthy resolvers to dodge
    per-resolver rate limits;
  - `mirror` — send every packet to the top-K resolvers at once; duplicates
    are dropped server-side, first reply wins.
- **Reliable transport over DNS**: per-stream reassembly, selective ACKs
  (base + 64-bit mask), adaptive RTT/RTO with exponential backoff, an
  in-flight window, and immediate fast-forward of stream data.
- **Compact wire format**: 10-byte DATA header uplink (seq/stream/offset/flags
  + payload), raw ciphertext in TXT downlink (no base32 on the reply path).
- **Modern crypto**: AES-256-GCM (hardware accelerated), per-direction keys
  derived from a 32-byte PSK + random 5-byte session id (BLAKE2b-KDF),
  freshness-checked timestamped HELLO against replay, cid-bound AAD.
- **SOCKS5 local proxy** (no-auth) — point your browser, curl, or any
  proxy-aware tool at `127.0.0.1:1080`.
- **Direct upstream mode** — the server dials whatever the client's app asked
  for (remote DNS resolution, no leaks), plus fixed `tcp:host:port` mode.
- **Single ~1 MB static binary** for linux / macOS / Windows (via CI).

> **Honest expectations.** All DNS tunnels are slow — a few KB/s to a few
> dozen KB/s per resolver in the real world, depending on resolver rate
> limits. Artery is for messaging, DNS, and light browsing when everything
> else is dead — not for video.

## Quick start

# Prebuilt binary: `artery-linux-x86_64` in this repo (stripped, x86_64, glibc 2.27+) — no toolchain needed. Build from source for other platforms.

### 0. Build (or grab a release binary)

```sh
# install the Blood toolchain (Linux x86_64 / arm64, macOS arm64)
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"

git clone https://github.com/<you>/artery-dns && cd artery-dns
blood check && blood test
blood build -o artery
```

Requires Clang 16+ (`sudo apt install clang lld` on Debian/Ubuntu).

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
```

or with a config file (see [`examples/server.json`](examples/server.json)):
`sudo ./artery server --config server.json`. Full walkthrough including DNS
records and systemd in [docs/DEPLOY.md](docs/DEPLOY.md).

### 3. Client

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9 \
  --socks 127.0.0.1:1080
```

### 4. Scan resolvers first (do this before trusting a list)

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000
```

```
resolver,reachable,rtt_ms,tunnel_ok,max_ping
1.1.1.1,true,42,true,105
8.8.8.8,true,38,true,105
...
```

`tunnel_ok=true` means the *encrypted tunnel path* through that resolver was
verified end-to-end — put the winners into your client config. `max_ping` is
the largest uplink payload that survived; keep `query_payload` below it.

### 5. Use it

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

Point Firefox/System Proxy at `socks5://127.0.0.1:1080`. For Android, pair
with any SOCKS-capable VPN app.

## Configuration

Everything is JSON + CLI overrides. See [`examples/`](examples/) for annotated
files:

| key | default | meaning |
|---|---|---|
| `socks_listen` | `127.0.0.1:1080` | local SOCKS5 listener |
| `domain` | – | your delegated tunnel subdomain |
| `psk` | – | base64 32-byte shared key (`artery keygen`) |
| `resolvers` | – | resolver IPs/host:port list |
| `mode` | `failover` | `failover` / `roundrobin` / `mirror` |
| `mirror_k` | `2` | resolvers per packet in mirror mode |
| `query_payload` | `120` | uplink bytes per DNS query (use scan's `max_ping`) |
| `down_payload` | `1100` | TXT payload budget per reply |
| `window` | `32` | in-flight packet cap (protects resolver rate limits) |
| `poll_ms` / `idle_poll_ms` | `100` / `2000` | downlink poll cadence |
| `timeout_ms` | `900` | watchdog: silence → failover, lost session → re-HELLO |

## How it survives (design notes)

- **One dead resolver never kills the tunnel.** The watchdog counts silence,
  strikes silent resolvers, rotates, cools them down, and re-probes later.
  A lost session is detected and replaced with a fresh HELLO automatically.
- **Rate limits are respected, not fought.** The in-flight window, the poll
  cadence and RTO backoff bound the query rate; `roundrobin` spreads the
  remainder across resolvers.
- **Replay is bounded.** HELLO carries a timestamp checked against the server
  clock (±2 min); a re-handshake with an older timestamp than the session's
  start is dropped.
- **Forged answers are rejected.** Every uplink/downlink datagram is an
  AEAD-open; hijacked resolvers injecting junk fail the tag and are answered
  with NXDOMAIN.

Protocol details: [docs/PROTOCOL.md](docs/PROTOCOL.md).
Comparison with the tools that inspired it: [docs/COMPARISON.md](docs/COMPARISON.md).

## Repository layout

```
main.blood            CLI: keygen / server / client / scan
src/b32.blood         base32 + DNS label helpers
src/dnsmsg.blood      DNS wire codec (TXT + EDNS0, compression pointers)
src/wire.blood        tunnel packet formats
src/cryptoutil.blood  PSK → per-direction keys, AEAD envelope
src/sess.blood        ARQ: windows, SACK, RTT/RTO, stream reassembly
src/balancer.blood    resolver health + failover/rr/mirror strategies
src/socks5.blood      SOCKS5 handshake + compact target header
src/client.blood      client event loop (SOCKS5 + pump + pool)
src/server.blood      server event loop (DNS :53 + sessions + upstream)
src/scan.blood        resolver scanner (plain / e2e / MTU probes)
src/config.blood      config structs + helpers
```

## Threat model & limits

Artery defeats *availability* attacks (shutdowns, resolver blackholing). It is
not anonymity: your VPS sees your traffic, and DNS-tunnel metadata (query
sizes, timing) is observable. The crypto is std.crypto (AES-256-GCM +
BLAKE2b) — unaudited, like the rest of pre-1.0 Blood. Use it for access, not
for hiding.

## License

MIT — see [LICENSE](LICENSE). Use responsibly and in accordance with your
local laws; this is a tool for reaching the open internet when it is being
withheld.
