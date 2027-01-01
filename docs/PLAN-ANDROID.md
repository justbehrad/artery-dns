# Android plan (post-2.1) — work package for the next contributor

**Principle:** the artery binary stays the engine; Android wraps it. Nothing
in this plan changes the wire protocol or the default resolver path.

## Status today (2.1.0)

- Termux path works: `scripts/install-termux.sh` builds from source on
  arm64, DEPLOY/README cover pairing with any SOCKS-capable VPN app.
- Persian guide (`docs/GUIDE-FA.md`) walks non-technical users through it.
- **Gap:** no APK; users must install Termux + a separate VPN app.

## A1 — Verify the Termux path continuously (P0, S)

1. CI job (manual trigger) on an android-emulator? Too heavy — instead a
   **Termux build matrix job** is not possible on GH runners; keep a
   documented, dated manual test (Galaxy/Pixel, Android 13/14/15) in
   `docs/DEPLOY.md` and bump the date each release.
2. Add `artery doctor` (S): one command that prints everything support
   needs — version, resolver list health (last scan), battery-optimization
   state hint, listeners bound, last watchdog/failover counters.

## A2 — The APK: thin wrapper (P1, L)

Architecture (study SlipNet's client and SocksDroid before writing code):

- **Engine:** the artery binary, cross-compiled for
  `aarch64-linux-android` (bionic). Task R-1: verify Blood can target
  Android (NDK clang + `--target aarch64-linux-android`); if not, ship a
  **static musl** aarch64 build executed directly by the APK (Android can
  exec bundled native binaries into app-private dirs). This decision gates
  everything — do it first, timebox a week.
- **VPN layer:** VPNService (no root) tunned via a **tun2socks** bridge to
  artery's local SOCKS listener — same approach as W5 on Windows, chosen so
  the engine stays unchanged.
- **Per-app split tunneling** comes free with Android's
  `addAllowedApplication` (map it to a simple app list UI; do NOT try to
  merge it with artery's `rules_file` — they compose: Android filters WHICH
  apps enter the VPN, `rules_file` decides tunnel-vs-direct per target).
- **Lifecycle:** foreground service + permanent notification (Android
  requirement), `START_STICKY`, battery-optimization exemption prompt
  (`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` intent) — a tunnel that Android
  silently kills is the #1 support complaint in the field.
- **Config import:** QR (the `artery://` link) via zxing-embedded **offline
  decode only** — never a web QR service (PSK leak). Plus "paste link" and
  file import. Then `artery doctor` runs and the tunnel starts.
- **Minimum viable UI:** one screen — status (established, resolver health
  from the HUD data path), resolvers editor, rules editor (later), QR
  import, logs share button (with PSK redacted! scan logs for the psk
  string before sharing).

## A3 — Engine-side additions Android needs (P1, S)

1. **`--status-json PATH`** (or the control socket from roadmap Track D1):
   the wrapper polls a small JSON instead of parsing the HUD line — stable
   interface, also serves the Windows tray.
2. **SIGHUP-free reload**: Android can't send signals to a bundled binary
   easily; the control socket handles "resolvers changed → re-scan and
   re-pick" without restarting the process.
3. **Battery-aware polling**: `idle_backoff_max_ms` already goes to 60 s;
   expose a `--battery` preset that leans harder (90 s idle cap, tighter
   cwnd) — Doze is aggressive and the tunnel must survive it.

## A4 — Distribution (P2, M)

1. Direct APK download from GitHub Releases (checksums as always).
2. F-Droid: possible (MIT-compatible); requires reproducible builds —
   the pinned toolchain + `package.lock` + SOURCE_DATE_EPOCH work already
   lands us close; document the r8/gradle reproducibility gap honestly.
3. Do NOT ship via Play with circumvention wording — Play policy risk;
   neutral description ("private DNS tunnel to your own server").

## A5 — Android-specific test checklist (per release)

- Airplane-mode toggle → tunnel reconnects (watchdog re-HELLO) < 30 s.
- Doze (screen off, 1 h) → still passing traffic on resume.
- Wi-Fi ↔ mobile switch → resolver pool failover, no session loss.
- QR import → `doctor` clean → SOCKS through tunnel.
- Per-app list: excluded app reaches the internet directly, included app
  goes through the tunnel.
- Battery: < 3%/h background drain target with idle backoff maxed.
