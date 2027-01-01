# Deploying the artery server (v2)

## 1. What you need

- A VPS outside the censored network (any 1-core/512 MB box is plenty).
- A domain you control. For the examples: `yourdomain.com`.
- One of ports 53/UDP free (or DNAT from 53). Optional: a TCP/53 or TCP/5353
  listener for the TCP transport.

Fast paths: `scripts/install-server.sh` automates steps 2–5 on a fresh VPS;
`docker compose up -d` runs the server from the included image.

## 2. DNS records (at your registrar / DNS host)

Delegate a subdomain so its queries travel the world's resolvers and land on
your server:

```
ns.yourdomain.com.        A      203.0.113.10     ; your VPS
t.yourdomain.com.         NS     ns.yourdomain.com.
```

- Keep the tunnel subdomain **short** (`t.`) — every byte of domain is a byte
  less payload per query. `uplink_budget` prints the exact per-domain budget;
  the client enforces it at startup.
- The `A` record of `ns.` must point at the VPS that runs `artery server`.
- Verify before anything else:

```sh
dig +short NS t.yourdomain.com        # → ns.yourdomain.com.
dig +short A ns.yourdomain.com        # → your VPS IP
```

## 3. Generate the key(s)

```sh
./artery keygen
# psk: <base64…>       ← one key on both sides; treat it like a password
```

For several users, add named entries to `psks` in `server.json` (each gets its
own derived key_id; sessions are isolated per key). Rotate by adding the new
key, telling users, then removing the old one — no forced simultaneous
restart.

## 4. Run the server

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53 \
  --listen-tcp 0.0.0.0:5353
```

Port 53 needs root or `CAP_NET_BIND_SERVICE`:

```sh
sudo setcap cap_net_bind_service=+ep ./artery     # then run without sudo
```

Upstream modes:

- `--upstream direct` (default): the server dials whatever the client's app
  requested — a full proxy, destinations resolve on the VPS (no DNS leaks).
  IPv4, IPv6 and domain targets are supported; domain resolution and connect
  are bounded so one dead target cannot freeze the loop.
- `--upstream tcp:127.0.0.1:22`: every stream is relayed to one fixed target,
  e.g. sshd — classic DNSTT-over-ssh setups.
- `allow_targets` / `blocked_targets`: suffix-based egress filter for
  multi-user servers (blocked targets answer OPEN_ERR reason 4).

Smoke-test from your laptop (dig should answer NXDOMAIN — that is the tunnel
endpoint looking like a normal authoritative NS):

```sh
dig @203.0.113.10 t.yourdomain.com TXT
```

### systemd unit

`/etc/systemd/system/artery.service`:

```ini
[Unit]
Description=artery DNS tunnel server
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/artery server --config /etc/artery/server.json
Restart=always
RestartSec=3
AmbientCapabilities=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
DynamicUser=yes

[Install]
WantedBy=multi-user.target
```

`/etc/artery/server.json` (v2 fields — see `examples/server.json` for all):

```json
{
  "listen": "0.0.0.0:53",
  "listen_tcp": "0.0.0.0:5353",
  "domain": "t.yourdomain.com",
  "psk": "<base64 PSK>",
  "upstream": "direct",
  "max_sessions": 256,
  "down_payload": 1100,
  "max_qps_per_src": 20,
  "log_level": "info"
}
```

```sh
sudo systemctl enable --now artery
journalctl -u artery -f
```

Monitoring for free: a UptimeRobot **UDP monitor** on `ns.yourdomain:53`
(free tier includes UDP) plus a healthchecks.io dead-man ping from the server.

## 5. Client side

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000
```

Build `resolvers.txt` from the resolvers that answer `tunnel=yes` — mix public
resolvers (1.1.1.1, 8.8.8.8, 9.9.9.9), your ISP's, and at least one `tcp://`
entry. Keep `query_payload` at or below the smallest `max_query` you saw; the
client refuses configs that exceed the domain budget and tells you the max.

`/etc/artery/client.json` (v2 — see `examples/client.json` for all):

```json
{
  "socks_listen": "127.0.0.1:1080",
  "http_listen": "127.0.0.1:8080",
  "domain": "t.yourdomain.com",
  "psk": "<base64 PSK>",
  "resolvers": ["1.1.1.1", "8.8.8.8", "9.9.9.9", "tcp://9.9.9.9:53"],
  "mode": "failover",
  "query_payload": 110,
  "down_payload": 1100,
  "window": 32,
  "poll_ms": 100,
  "timeout_ms": 900,
  "hud": true,
  "log_level": "info"
}
```

```sh
./artery client --config client.json
curl --socks5-hostname 127.0.0.1:1080 https://ifconfig.me   # → VPS IP
```

Client systemd (user unit, no root needed — the client binds high ports):

```ini
# ~/.config/systemd/user/artery-client.service
[Unit]
Description=artery client

[Service]
ExecStart=%h/artery client --config %h/.artery/client.json
Restart=always
RestartSec=5

[Install]
WantedBy=default.target
```

Android: install Termux (F-Droid build), copy the arm64 binary and the client
config, run the same command; pair Termux's SOCKS5 with a SOCKS-capable VPN
app (SocksDroid, Every Proxy, or v2rayNG's SOCKS inbound). On Windows/macOS,
`--socks` + system proxy settings, or `http_listen` + PAC.

## 6. Tuning for hostile networks

- **Silence on UDP 53 to public resolvers?** Keep one `tcp://` resolver in the
  list (auto-fallback kicks in after 4 silent rounds) or run the server's
  `listen_tcp`. `mode: "mirror"` with `mirror_k: 3` sends every packet to K
  resolvers during blackouts.
- **Small MTU paths?** Drop `query_payload` to the scanner's `max_query`
  (often 60–120). Smaller queries are slower but sneak through. The startup
  validation tells you the exact maximum for your domain.
- **Rate-limited resolvers?** Lower `window`, raise `poll_ms`, switch to
  `roundrobin` (spreads rate-limit budgets) or `aggregate` (splits the
  congestion window across resolvers).
- **Idle but connection kept?** Nothing to do — idle polls back off to
  `idle_backoff_max_ms` automatically (quieter during blackouts).
- **Queried sizes look suspicious?** `pad_pow2: true` (default) folds sizes
  into power-of-two buckets; `compress: true` shrinks HTTP-ish downlinks.

## 7. Operational notes

- One PSK = one trust domain; with `psks` you can revoke a single user by
  removing their entry and reloading.
- The server keeps at most `max_sessions` (oldest evicted); idle sessions die
  after 3 minutes; `max_qps_per_src` token-buckets per source before crypto.
- The endpoint answers NXDOMAIN to everything that is not a valid tunnel
  datagram — it blends with a quiet authoritative NS. Invalid tunnel traffic
  is silently dropped (indistinguishable from packet loss).
- `artery update` checks GitHub Releases (never downloads or executes by
  itself); verify SHA256SUMS before replacing a binary.
