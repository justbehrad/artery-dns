# Deploying the artery server

## 1. What you need

- A VPS outside the censored network (any 1-core/512 MB box is plenty).
- A domain you control. For the examples: `yourdomain.com`.
- One of ports 53/UDP free (or DNAT from 53).

## 2. DNS records (at your registrar / DNS host)

Delegate a subdomain so its queries travel the world's resolvers and land on
your server:

```
ns.yourdomain.com.        A      203.0.113.10     ; your VPS
t.yourdomain.com.         NS     ns.yourdomain.com.
```

- Keep the tunnel subdomain **short** (`t.`) — every byte of domain is a byte
  less payload per query.
- The `A` record of `ns.` must point at the VPS that runs `artery server`.
- Verify before anything else:

```sh
dig +short NS t.yourdomain.com        # → ns.yourdomain.com.
dig +short A ns.yourdomain.com        # → your VPS IP
```

## 3. Generate the key

```sh
./artery keygen
# psk: <base64…>       ← one key on both sides; treat it like a password
```

## 4. Run the server

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
```

Port 53 needs root or `CAP_NET_BIND_SERVICE`:

```sh
sudo setcap cap_net_bind_service=+ep ./artery     # then run without sudo
```

Upstream modes:

- `--upstream direct` (default): the server dials whatever the client's app
  requested — a full proxy, destinations resolve on the VPS (no DNS leaks).
- `--upstream tcp:127.0.0.1:22`: every stream is relayed to one fixed target,
  e.g. sshd; then `ssh -o ProxyCommand='socks5…'` style setups behave like
  classic DNSTT-over-ssh.

Smoke-test from your laptop (dig should answer NXDOMAIN — that is the tunnel
endpoint looking like a normal NS):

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

`/etc/artery/server.json`:

```json
{
  "listen": "0.0.0.0:53",
  "domain": "t.yourdomain.com",
  "psk": "<base64 PSK>",
  "upstream": "direct",
  "max_sessions": 256,
  "down_payload": 1100,
  "verbose": false
}
```

```sh
sudo systemctl enable --now artery
journalctl -u artery -f
```

## 5. Client side

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000
```

Build `resolvers.txt` from the resolvers that answer with `tunnel_ok=true` —
mix public resolvers (1.1.1.1, 8.8.8.8, 9.9.9.9, your ISP's, DoT-less
locals). Keep `query_payload` at or below the smallest `max_ping` you saw.

`/etc/artery/client.json` (or CLI flags):

```json
{
  "socks_listen": "127.0.0.1:1080",
  "domain": "t.yourdomain.com",
  "psk": "<base64 PSK>",
  "resolvers": ["1.1.1.1", "8.8.8.8", "9.9.9.9"],
  "mode": "failover",
  "mirror_k": 2,
  "query_payload": 120,
  "down_payload": 1100,
  "window": 32,
  "poll_ms": 100,
  "idle_poll_ms": 2000,
  "timeout_ms": 900,
  "verbose": false
}
```

```sh
./artery client --config client.json
curl --socks5-hostname 127.0.0.1:1080 https://ifconfig.me   # → VPS IP
```

## 6. Tuning for hostile networks

- **Silence on UDP 53 to public resolvers?** Try `mode: "mirror"` with
  `mirror_k: 3` and add every resolver you found — during blackouts different
  resolvers fail at different moments.
- **Small MTU paths?** Drop `query_payload` to the scanner's `max_ping`
  (often 60–120). Smaller queries are slower but sneak through.
- **Rate-limited resolvers?** Lower `window` (16), raise `poll_ms`, or switch
  to `roundrobin`.
- **Server unreachable via UDP?** Some networks pass TCP/53 to resolvers;
  run a second server copy and point part of the resolver list at it.
  (Native TCP-DNS transport is on the roadmap — see README.)

## 7. Operational notes

- One PSK = one trust domain; rotate with `artery keygen` when in doubt
  (restart both sides).
- The server keeps at most `max_sessions` (oldest evicted); idle sessions die
  after 3 minutes.
- The endpoint answers NXDOMAIN to everything that is not a valid tunnel
  datagram — it blends with a quiet authoritative NS.
