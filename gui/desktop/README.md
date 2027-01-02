# artery-gui — easy desktop GUI

One small binary, no dependencies: run it, your browser opens a local page
(Persian RTL by default, English toggle), and you manage everything with
buttons — no config files to edit by hand.

```sh
artery-gui                 # http://127.0.0.1:8765, opens the browser
artery-gui --port 9000 --no-open
```

## What it does

- **Profiles** — name, engine, tunnel domain, key, resolvers (one per line),
  local proxy port, preset (survival / balanced / speed). Keys are stored in
  the per-user data directory and are **never shown again**; leaving the key
  field empty keeps the stored key.
- **Import an existing config** — paste an artery `client.json`, a
  MasterDnsVPN `client_config.toml` (with resolver lines), or plain
  `domain=`/`key=`/`resolver=` lines on your own machine and a profile is
  created from it. Never send a key-bearing config through a chat/bridge.
- **One-click connect/disconnect** — generates the engine config and starts
  the engine as a child process. Closing the GUI does not stop a running
  tunnel; only the disconnect button does.
- **Connect preflight** — before spawning, the GUI checks both proxy ports
  (SOCKS + HTTP) are free and that an artery PSK is the exact 43-char base64
  shape from `artery keygen`; if the engine still dies within the first
  seconds, the error message carries the last redacted log lines, so
  failures are readable instead of silent.
- **Ports** — each profile has a SOCKS port (default 1080) and an HTTP port
  (default 8080). If another proxy tool on your machine already uses those
  ports, change them in the profile (the engine would otherwise exit at
  startup).
- **Engine discovery** — the GUI looks for `artery.exe`/`artery` beside
  itself, in the working dir, in the data dir, and on Windows also in
  `%LOCALAPPDATA%\artery` and `%LOCALAPPDATA%\Programs\artery` (the
  artery-setup install dirs). The easiest install is the
  `artery-gui-bundle-windows-x86_64.zip` from Releases: engine + GUI
  already side by side.
- **Two engines**
  - *Artery* (default): writes `client.json` with `status_json_path` set, so
    the page shows live download/upload rates and healthy-resolver count
    from the frozen `status.json` contract. **Find working resolvers** runs
    `artery scan` for the profile.
  - *MasterDnsVPN* (optional sidecar, MIT — see
    [`docs/EXTERNAL-ENGINES.md`](../../docs/EXTERNAL-ENGINES.md)): writes a
    hardened `client_config.toml` (AES-256-GCM, loopback SOCKS only) plus
    `client_resolvers.txt`, then starts the MasterDnsVPN client **you**
    downloaded from its official repository. Artery does not bundle it.
- **Windows system proxy** (artery engine only, opt-in per profile): points
  the system proxy at artery's HTTP listener while connected and restores
  your previous proxy setting on disconnect.

## Where things live

| What | Where |
|---|---|
| Engine binaries | beside `artery-gui` (`artery`/`artery.exe`, optionally `masterdns-client` or `MasterDnsVPN_Client_*`) |
| Profiles + generated configs + log | per-user data dir: `%LOCALAPPDATA%\artery-gui` (Windows), `~/Library/Application Support/artery-gui` (macOS), `$XDG_DATA_HOME/artery-gui` or `~/.local/share/artery-gui` (Linux); override with `--data-dir` or `ARTERY_GUI_DATA` |

## Security notes

The page is served on **127.0.0.1 only** and every API call needs a
per-launch random token; mutations also require a custom header and JSON
content type, and the `Host` header must be exactly loopback — a random
website in your browser cannot drive your tunnel. Engine binaries are a
fixed allowlist beside the GUI (no PATH lookup, no shell), and keys travel
in config files only, never in process arguments or logs. The local SOCKS
proxy has no password, so any program on your computer can use it while
connected — that is the same trade-off as the CLI client.

WhiteDNS is proprietary source-available software; nothing of it (code, UI,
assets, config format, branding) is used here. See
[`docs/EXTERNAL-ENGINES.md`](../../docs/EXTERNAL-ENGINES.md).

## Theme

The palette follows the شاهرگ arterial design language from
[`gui/BUILD-GUIDE.md`](../BUILD-GUIDE.md): near-black `#0a0a0c` background,
arterial red `#e5484d` accents, functional green only for healthy state —
the same tokens the `artery hud` TUI uses, so the two GUIs read as one
product. First-run guide for operators/agents:
[`docs/AGENT-RUNBOOK.fa.md`](../../docs/AGENT-RUNBOOK.fa.md).

## Build

```sh
cargo test --release
cargo build --release            # target/release/artery-gui
cargo build --release --target x86_64-pc-windows-gnu   # artery-gui.exe
```

Std-only Rust, like `installer/windows`. CI builds and tests it on Windows;
the release workflow ships `artery-gui-windows-x86_64.exe` with checksums.

## فارسی

این رابط کاربری ساده برای وصل شدن با یک کلیک است: پروفایل بساز، دامنه و
کلید و حل‌کننده‌ها را وارد کن، دکمه اتصال را بزن. سرعت و وضعیت حل‌کننده‌ها
زنده نمایش داده می‌شود. موتور دوم اختیاری است و فایلش را باید خودت از
مخزن رسمی‌اش بگیری و کنار برنامه بگذاری. کلید بعد از ذخیره دیگر نمایش
داده نمی‌شود و صفحه فقط روی همین رایانه کار می‌کند.
