# Windows plan (post-2.1) — work package for the next contributor

**Principle:** Windows users get the SAME engine, zero-new-surface. Every
feature below is additive; the plain UDP/TCP resolver path stays the default
and nothing here can break it.

## Status today (2.1.0)

- CI builds `artery-windows-x86_64.exe` + SHA256SUMS on every tag
  (windows-latest is green: check+lint+test).
- The binary is a console app: `artery client --config client.json` +
  local SOCKS5/HTTP listeners work; no service, no installer, no tray.
- **Gap O-11:** TLS trust reads PEM bundles — no Windows cert store.

## W1 — Make the released .exe actually verified (P0, S)

1. On a windows runner after build: run `artery version`, `artery keygen`,
   `artery scan` against a public resolver, and a local SOCKS fetch
   (extend `tests/e2e/e2e.sh` with a `--smoke` mode that needs only the
   binary + curl + python). Attach the smoke log to the release.
2. Add arm64: `blood build --target aarch64-pc-windows-msvc` if the
   toolchain supports it (task: verify; else document "x64 only, run under
   emulation not supported").
3. Ship a CA PEM bundle inside the release zip (`ca-bundle.pem`, Mozilla
   roots) and make `dotransport.load_trust` try `<exe-dir>\ca-bundle.pem`
   and `%ProgramFiles%\artery\ca-bundle.pem` (fixes O-11 without store
   integration).

## W2 — Trust store integration (P1, M)

- Read the Windows certificate store (CryptoAPI: `CertOpenSystemStore` via
  the FFI path Blood already uses for AWS-LC), export roots to the trust
  store, fall back to the bundled PEM. Gate behind the same
  `dotransport.load_trust` chain so Linux/mac paths are untouched.
- Acceptance: `tls://9.9.9.9` and `https://cloudflare-dns.com/dns-query`
  resolvers work on a clean Windows 11 VM without `SSL_CERT_FILE`.

## W3 — Service mode + autostart (P1, S)

- Client as a Windows service: document `sc.exe create artery binPath= ...`
  with a wrapper that writes `%ProgramData%\artery\client.log`; or ship a
  2-line WinSW config in the zip. The service only runs the CLIENT
  (`artery client --config ...`) — the server stays a Linux story.
- Per-user autostart alternative (no admin): shortcut in
  `shell:startup` pointing at a `start-artery.cmd` with
  `--profile default --hud`.
- Acceptance: survives reboot, reconnects after network change (the
  watchdog/re-HELLO already handles flap — verify 5 min of Wi-Fi toggling).

## W4 — System-wide traffic without TUN (P1, S)

Do NOT build a TUN stack now. Windows system proxy covers the 90% case:

1. Document + script (`set-system-proxy.ps1` / undo script) WinINET proxy
   registration pointing at the local HTTP listener + PAC
   (`http://127.0.0.1:<port>/pac`).
2. Verify with: Edge, Chrome, Firefox (manual), pip, git, Windows Update
   (update traffic usually bypasses user proxy — document honestly).
3. Note: SOCKS-only apps use `127.0.0.1:1080` directly.

## W5 — TUN mode (P2, L) — the real "VPN feeling"

- Use **wintun.dll** (WireGuard's driver, signed by WireGuard
  Development Group) + a user-space TCP/IP side: honest options are
  (a) bundle `tun2socks` (BSD-licensed, standalone exe, speaks SOCKS5 to
  artery) — recommended, zero engine changes; or (b) implement SOCKS
  ingestion in-engine. Choose (a): an optional `artery-tun.cmd` that starts
  wintun + tun2socks pointed at artery's SOCKS listener.
- Requires admin once for the driver; document the prompt.
- Linux/Android equivalents already exist via other tools; keep TUN
  OS-specific, never in-engine.

## W6 — UX & distribution (P2, M)

- Tray app phase 2 (shared with Android work: same `artery status` JSON on a
  loopback control socket — see roadmap Track D1): start/stop, resolver
  health, HUD text into a tooltip.
- Installer: keep the zip + `install.ps1` (checksum-verified) for v2.2;
  winget manifest only after the binary is signed. Code signing: document
  the self-signed cert route (`New-SelfSignedCertificate` + trusted-root
  install on the user's own machine) honestly — SmartScreen warnings
  otherwise; real Authenticode certs cost money and are a maintainer
  decision.
- Auto-update stays REPORT-ONLY by policy (SECURITY.md). If it ever changes,
  it must verify a detached signature against a pinned key first.

## W7 — Windows-specific risks checklist

- Windows Defender / SmartScreen false positives: pre-empt with a
  "how to verify" page (SHA256SUMS + `Get-FileHash`).
- Some AV/NGFW products intercept TLS on 443: DoH/DoT from a Windows client
  may be fingerprinted by the AV, not the censor — document.
- Termux/WSL users: WSL2 networking (NAT) works with the Linux binary —
  cheaper than a native exe for power users; document both.
