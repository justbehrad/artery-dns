# Deploying the artery server (v2)

## 1. What you need

- A VPS outside the censored network (any 1-core/512 MB box is plenty).
- A domain you control. For the examples: `yourdomain.com`.
- One of ports 53/UDP free (or DNAT from 53). Optional: a TCP/53 or TCP/5353
  listener for the TCP transport.

Fast paths: `scripts/install-server.sh` automates steps 2–5 on a fresh VPS;
`docker compose up -d` runs the server from the included image.

### The installer contract (`scripts/install-server.sh`)

POSIX sh, meant to be inspected and run (`sh install-server.sh`, never
`curl | sh`). Behavior, v2.1 onward:

- **Checksums fail-closed.** The release's `SHA256SUMS.txt` is mandatory; a
  missing, truncated, or mismatching checksum aborts before anything is
  written to disk. The old "skip verification when the list is absent"
  fallback is gone — an unverified binary is never installed.
- **Idempotent.** Re-running is safe: if `/usr/local/bin/artery` already
  matches the release checksum (and `artery version` runs), the download is
  skipped; an existing `/etc/artery/server.json` is kept (it holds the PSK)
  unless `--force-config` is passed.
- **Pinning.** `--version v2.1.0` installs a fixed release; the default is
  "latest" resolved through the GitHub API.
- **Unattended.** `--unattended` drives everything from flags or env
  (`ARTERY_DOMAIN`, `ARTERY_PSK`, `ARTERY_VERSION`, `ARTERY_LISTEN`,
  `ARTERY_LISTEN_TCP`, `ARTERY_REPO`, `ARTERY_FORCE_CONFIG`). Missing
  `--domain` is a hard error; a missing PSK is generated via
  `artery keygen` and printed exactly once.
- **Dry run.** `--dry-run` prints every action (download, verify, install,
  unit write, `systemctl enable`) without side effects; `--systemd-disable`
  installs files but does not enable the service.

```sh
sudo ARTERY_DOMAIN=t.yourdomain.com ARTERY_PSK=<base64> \
  sh install-server.sh --unattended --listen-tcp 0.0.0.0:5353
```

The script is read-verified (POSIX `sh -n` clean as of 2027-01); run it on a
throwaway VPS first when you can and report any drift upstream.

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

#### Android / Termux in full

1. Install **Termux from F-Droid** (the Play Store build is outdated and
   unmaintained — do not use it). First run: `pkg update && pkg upgrade`.
2. One-shot build: `sh scripts/install-termux.sh` — it installs
   clang/git/curl via `pkg`, the Blood toolchain (a SHA256-verified tarball
   into `~/.local/blood`, never `curl | sh`), clones the repo, runs
   `blood check` + `blood test --engine vm`, and builds `./artery`.
3. **Bionic vs glibc.** The prebuilt Blood toolchain targets glibc; stock
   Termux runs Bionic. If `blood --version` fails after install, run the
   script inside a stock Debian via proot-distro instead:
   `pkg install proot-distro && proot-distro install debian && proot-distro
   login debian`, then (inside it) `pkg install -y clang git curl` and re-run
   `install-termux.sh`; the produced `artery` is a normal Linux arm64 binary
   usable from Termux. Verify this pairing on your own device — it is
   read-documented, not verified on hardware (2027-01).
4. `blood test` **without** `--engine vm` may fail on Termux: `lld` and some
   native toolchain pieces are often missing there. That is an environment
   limit, not a code failure — use `blood test --engine vm` on-device.
5. Keep the client alive: Android Settings → Apps → Termux → Battery →
   **Unrestricted** (battery-optimization exemption), and run
   `termux-wake-lock` while the client works.
6. Pair apps with the local listeners:
   - SOCKS5 `127.0.0.1:1080` — SocksDroid, Every Proxy, or a SOCKS inbound in
     v2rayNG (VPN-service front for all apps).
   - HTTP `127.0.0.1:8080` — set `"http_listen": "127.0.0.1:8080"` in
     client.json (PAC at `http://127.0.0.1:8080/pac`). In Firefox: manual
     proxy, or `about:config`: `network.proxy.socks=127.0.0.1`,
     `network.proxy.socks_port=1080`, `network.proxy.socks_remote_dns=true`.

On Windows/macOS: `--socks` + system proxy settings, or `http_listen` + PAC.
Persian step-by-step for non-technical users: [GUIDE-FA.md](GUIDE-FA.md).

#### Windows in full (client + the `artery hud` TUI dashboard)

The dashboard ships inside the same binary (`artery hud`) — no second
download. `scripts/install-hud.ps1` (per-user, **no admin**) wires it up:

1. Download the release zip **and its `SHA256SUMS.txt`** from the same
   GitHub Release. Verify before running anything (PLAN-WINDOWS W7):
   `Get-FileHash .\artery.exe -Algorithm SHA256` vs the manifest line.
   SmartScreen may warn on unsigned builds — Properties → Unblock only
   after the hash matches.
2. Install + integrate (verify hashes, copy binaries + `client.json`,
   add a Windows Terminal "Artery HUD" profile, Start-Menu shortcut):

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/install-hud.ps1 `
     -Zip artery-windows-x86_64.zip -ClientConfig client.json
   ```

   Headless box / servers: add `-NoTerminalProfile -NoAutostart`.
3. Make the HUD live: `client.json` needs the GUI-0 contract enabled —
   `"status_json_path": "C:\\Users\\<you>\\AppData\\Local\\Programs\\artery\\status.json"`
   (or any path), `"status_json_interval_ms": 1000`. The HUD reads
   `./status.json` in its working directory when no `--status-json` is
   given, and the script warns when the two do not line up.
4. Autostart (unless `-NoAutostart`): `shell:startup` shortcuts relaunch
   the headless client (`artery-client.cmd`) and the HUD window on login —
   the W3 per-user pattern; closing the HUD never stops the tunnel (it is a
   read-only client of `status.json`, see
   [gui/STATUS-CONTRACT.md](../gui/STATUS-CONTRACT.md)).

Honest status (2027-01-02): the script is written against the
PLAN-WINDOWS W3/W6 patterns but has **not been executed on a real Windows
11 VM** yet (no Windows runner in this sandbox) — treat step outputs as
the acceptance checklist from ROADMAP-GUI GUI-2 and report failures as
issues. A Windows service mode (`sc.exe`/WinSW) stays W3 future work.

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
