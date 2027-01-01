# GUI roadmap — Windows & Android (2027-01-02)

> نسخهٔ فارسی کامل: [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md)
> This file is the *GUI track* of the project. It complements (never
> replaces) `docs/ROADMAP.md` Track D (D1 control surface, D4 tray/GUI
> phase 2), `docs/PLAN-WINDOWS.md` (W1–W7) and `docs/PLAN-ANDROID.md`
> (A1–A5). Everything here is **additive**: the engine, the wire protocol
> and the default resolver path are untouched.

## 0. Where we stand

| Asset | Status |
|---|---|
| `--hud` one-line status (throughput, sparkline, events) | shipped (v2.1), `src/hud.blood` |
| **status.json v1 contract (GUI-0)** | **shipped — `src/status.blood`, `gui/STATUS-CONTRACT.md`; opt-in `status_json_path`** |
| **Full-screen TUI dashboard** (4 tabs, real pkg/tui rendering, live status.json) | **shipped as `artery hud` — `src/hud_tui.blood`** |
| `gui/prototype` (demo-data twin, teaching artifact) | kept green — `gui/prototype` |
| `admin_listen`/`control_token` config (loopback, token ≥ 16) | config validated; the control protocol itself is Track D1 |
| Windows GUI | none (TUI + planned tray in W6/GUI-3) |
| Android GUI | none (Termux + third-party VPN apps, per A1) |

**The one big rule:** every GUI is a *client* of the engine through a small,
versioned status contract (GUI-0). No GUI code ever links the engine; a dead
GUI must never take the tunnel down (the engine keeps running headless).

```
                ┌────────────────────────────┐
 apps ──► SOCKS5/HTTP ──► artery client ──► resolvers ──► server
                │   (engine, unchanged)     │
                └── status.json / control ──┘
                        │ loopback only, token-authenticated (D1)
        ┌───────────────┼───────────────────┐
        ▼               ▼                   ▼
   pkg/tui TUI     Windows tray        Android wrapper
  (gui/prototype)  (Tauri/WinUI,       (Kotlin/Compose +
   ships first      GUI-4)             VPNService, GUI-5)
```

## 1. Milestones

Effort: S ≤ 3 days · M ≤ 2 weeks · L = multi-week. Each milestone has an
acceptance checklist; a milestone is done when CI is green and the checklist
is pasted into its PR.

### GUI-0 — the status contract (P0, S) — *enabler for everything*
- Define `status.json` v1, written by the engine on a loopback path/ socket
  (this is Track D1's `--status-json PATH` first deliverable, landed *before*
  the control protocol): `version`, `est`, `mode`, `domain`, `uptime_s`,
  `window`, `rates {up_bps, down_bps}`, `samples[120]`, `events[8]`,
  `resolvers[] {addr, rtt_ms, rcode, tunnel_ok, max_query, alive}`,
  `rules {default, count}`, `listeners[]`, `psk_fingerprint` (8 hex chars
  **only — never the PSK**), `pid`.
- Writer is additive: a struct + one dump function fed from the existing HUD
  path; no new threads, no network listener yet (file/pipe first).
- Acceptance: schema doc in `gui/STATUS-CONTRACT.md`; roundtrip test; TUI
  prototype renders the real JSON (demo data removed).

### GUI-1 — ship the TUI as `artery hud` (P0, S)
- Move `gui/prototype` into the engine package as the `hud` subcommand (or a
  workspace member that depends on the engine crate — whichever keeps
  `blood check/test` green for both). Wire GUI-0 data; keep `--hud` one-line
  mode untouched for scripts/SSH.
- Keyboard: tabs 1–4, ↑↓ select, `r` re-scan, `p` pause, `q` quit — already
  implemented in the prototype.
- Acceptance: e2e green; TUI shows a live failover event within 5 s of a
  resolver being silenced in the harness; no PSK string anywhere on screen
  (test greps the rendered frame).

### GUI-2 — Windows distribution of the TUI (P0, S) — *the pragmatic GUI now*
- Windows Terminal profile + Start-Menu shortcut via `install.ps1`
  (extends PLAN-WINDOWS W3's autostart and W6's UX without any new UI
  framework); `arteryhud.exe` next to `artery.exe` in the release zip.
- Acceptance: clean Windows 11 VM → install → TUI connects → survives
  reboot via `shell:startup` → SmartScreen/SHA256 verify documented
  (W7's checklist).

### GUI-3 — Windows tray/GUI phase 2 (P1, M)
- **Recommended stack: Tauri 2** (Rust + system webview, ~10 MB binary,
  sidecar-process model fits "GUI is a client of the engine") with the
  dashboard screens from `gui/screenshots/` as the design spec. **Fallback:
  C# WinUI 3** if deep OS integration (toast notifications, service control)
  dominates. **Blood `pkg/ui` stays the pilot track (GUI-5) — not the
  shipping path yet** (pre-alpha, no BC before 1.0).
- Features: start/stop the client process; live dashboard (status.json);
  resolver table; rules editor (`rules_file`); logs viewer with PSK
  redaction; `artery://` import via **offline** QR only (`qrencode`/zxing,
  never a web service — README policy); system-proxy toggle (W4 scripts).
- Acceptance: PSK never rendered or logged; closing the GUI leaves the
  tunnel up; memory < 150 MB.

### GUI-4 — Android APK phase 1 (P1, L) — *implements PLAN-ANDROID A2/A3*
- Engine: artery binary in the APK (R-1 bionic-vs-musl decision gates this —
  do it first, timebox a week); VPNService + tun2socks to the local SOCKS
  listener; foreground service + `START_STICKY`; battery-optimization
  exemption prompt.
- UI: Kotlin + Jetpack Compose, single-activity: status screen (est badge,
  rates, sparkline), resolver health, QR import (zxing-embedded, **offline
  decode only**), logs share button that redacts the PSK (scan + replace
  before `ACTION_SEND`).
- Acceptance: PLAN-ANDROID A5 checklist verbatim (airplane-mode reconnect
  < 30 s, Doze survival, Wi-Fi↔mobile failover, per-app list, < 3%/h drain).

### GUI-5 — Blood `pkg/ui` native pilot (P2, M) — *the same-language track*
- Feasibility spike, explicitly allowed to fail: pkg/ui on Windows (wgpu/
  wgpu-native, Vulkan/DX) rendering the same 4-tab dashboard against
  status.json. Deliverable = a written verdict + code in `gui/ui-native/`
  (not shipped either way in v2.x).
- Decision rule: adopt pkg/ui for shipping only when it reaches a stable
  1.0-ish release AND the spike runs on Win10 integrated GPUs without
  driver hazards. Until then Tauri/TUI carry the product (honest note in
  README).
- Web variant option: `ui.web` (WASM) is the *design-preview* path for the
  Android/Tauri screens — same widgets, no GPU driver risk; keep it a dev
  tool, not the product.

### GUI-6 — Android phase 2 (P2, M)
- Per-app split tunneling UI (`addAllowedApplication`), rules editor for
  `rules_file`, `--battery` preset toggle, `artery doctor` screen
  (PLAN-ANDROID A1.2), fa localization (GUI-7).

### GUI-7 — i18n (P2, S)
- All GUI surfaces localized `en`/`fa` reusing the `src/i18n.blood` pattern
  for engine-side strings; RTL pass for Persian in Tauri/Compose (the TUI
  stays LTR — document honestly: fa TUI = Latin UI strings, fa docs).

### GUI-8 — release engineering for GUIs (P2, S)
- Android: keystore + signed APK/AAB on Releases + checksums; F-Droid
  reproducibility notes per A4. Windows: self-signed Authenticode recipe
  (W6), winget only after real signing. TUI binary joins the existing
  SHA256SUMS artifact set.

## 2. Screen inventory (shared design language)

| Screen | TUI | Windows GUI | Android | Data source |
|---|---|---|---|---|
| Dashboard (est badge, rates, sparkline, events) | ✅ prototype | GUI-3 | GUI-4 | status.json |
| Resolver health table | ✅ | GUI-3 | GUI-4 | status.json |
| Rules editor (first-match-wins list) | ✅ read-only | GUI-3 | GUI-6 | rules_file |
| Log tail (+ share w/ PSK redaction) | ✅ | GUI-3 | GUI-4 | log file/socket |
| Settings (mode, budgets, pacing, lang) | — | GUI-3 | GUI-6 | client.json |
| Import (`artery://` QR/paste/file) | — | GUI-3 | GUI-4 | config only |
| Onboarding wizard (domain/PSK/records) | — | GUI-3 later | GUI-6 | `artery setup` output |
| Diagnostics (`artery doctor`) | — | GUI-3 | GUI-6 | doctor command |

## 3. Security rules for every GUI (non-negotiable)

1. The PSK is never displayed in full, never logged, never leaves the device
   except through `artery://` *export the user explicitly triggers*; log
   share/export greps-and-redacts first (test: rendered-frame grep in GUI-1,
   export-path grep in GUI-3/4).
2. QR import is **offline decode only** — no web QR generators, ever
   (existing README/ROADMAP policy).
3. No telemetry, no auto-update execution — report-only check stays
   report-only (SECURITY.md policy; W6).
4. GUIs bind nothing to non-loopback; the tray/app talks to the engine via
   the token-authenticated loopback contract (D1) only.
5. A crashed/frozen GUI never takes the tunnel down (GUI is a client; the
   engine runs headless).

## 4. Dependencies & risks

| Risk | Impact | Mitigation |
|---|---|---|
| `pkg/ui` pre-alpha (no BC, GPU drivers) | GUI-5 spike may fail | expected outcome is a written verdict; shipping path stays TUI→Tauri |
| Android NDK/bionic toolchain (R-1) | blocks GUI-4 | timeboxed decision first; musl-static fallback documented in A2 |
| Play policy on circumvention wording | distribution risk | A4's neutral description; direct APK + F-Droid first |
| status.json growth | contract churn | v1 schema frozen by GUI-0 acceptance; additive fields only after |
| PSK leakage through UI paths | credential exposure | rule 1 tests are release blockers |

## 5. What was already delivered by this track (2027-01-02)

- `gui/prototype` — runnable pkg/tui dashboard (4 tabs, keyboard, snapshot
  mode), 5 tests green, 0 lint findings, engine package untouched.
- `gui/screenshots/tab0..3.png` — real renders from the prototype's own
  rasterizer output.
- `gui/TUTORIAL-GUI.fa.md` — Persian tutorial: build/run the prototype on
  Windows/Linux/Termux + how the Blood GUI stack works.

### GUI-0 — delivered (2027-01-02)

- `src/status.blood` + `gui/STATUS-CONTRACT.md`: the frozen v1 status.json
  contract, written by the CLIENT engine. Opt-in config
  `status_json_path` (default "" = zero writes) + `status_json_interval_ms`
  (1000, validated 100..600000), flags `--status-json` /
  `--status-json-interval`. Written via `std.sys.Fs.write_atomic`; a failed
  write logs a warning and retries — it cannot crash the loop.
- `psk_fingerprint` = first 8 hex of unkeyed BLAKE2b over the raw PSK —
  never the PSK (roundtrip + leak tests).
- Wiring: one gated dump call in `serve()` next to the HUD render
  (`src/client.blood`, marked GUI-0 block; snapshot builder appended at
  file end). VM-tested: roundtrip, caps (120/8), fingerprint derivations,
  resolver/listener rows, validation bounds; the filesystem write executes
  natively in CI (MemFs idiom).

### GUI-1 — delivered (2027-01-02)

- The prototype moved into the engine as `artery hud`
  (`src/hud_tui.blood`): 4 tabs over REAL status.json data (demo data
  removed), keyboard 1-4 / ↑↓ / r / p / q unchanged, `--hud` one-line mode
  untouched. `--snapshot N` renders one real frame headlessly.
- Architecture: engine package module (deps `tui`/`terminal`/`ui.tokens`
  added to `package.blood`, same pins as the prototype); terminal layers
  provided only in the `hud` dispatch; decision documented in
  `gui/README.md`.
- Theme: deep arterial red (#8A0303 family accents on near-black, dim gray
  text), EST badge red pulse, screenshots' layout kept as the spec.
- Acceptance test shipped: renders all four tabs from a snapshot that
  carries a fake PSK in every string field and asserts the full PSK never
  appears (native in CI; the VM refuses frame tests, so the pure
  scrub/clip/redaction logic is additionally VM-tested).
- **Honest gaps:** the "live failover within 5 s" e2e acceptance was NOT
  verified here — this environment has no clang, so no binary/e2e run
  exists; `tests/e2e/e2e.sh` + a native `artery hud` session must confirm
  it before release. Screenshots were not regenerated (prototype renders
  remain the design reference); `artery hud --status-interval` floor is
  250 ms.

### GUI-2 — delivered (script + docs; 2027-01-02)

- `scripts/install-hud.ps1` — per-user Windows distribution of the TUI
  (extends PLAN-WINDOWS W3's `shell:startup` autostart + W6's zip /
  checksum-verified installer pattern): verifies SHA256s against the
  release's `SHA256SUMS.txt` (W7 checklist; hard-fails on mismatch),
  copies `artery.exe` + the HUD launcher, adds a Windows Terminal profile
  (stable GUID, idempotent), a Start-Menu shortcut, and optional autostart
  of the headless client + HUD window.
- Because v2.x ships the dashboard INSIDE `artery.exe` (single entry
  package), the installer creates an `arteryhud.cmd` shim running
  `artery.exe hud --config …` — a future `arteryhud.exe` entry build is
  preferred by the script when present. Documented in `docs/DEPLOY.md`
  ("Windows in full": SHA256/SmartScreen verification, `status_json_path`
  requirement, reboot-survival via `shell:startup`).
- **Honest gaps:** no Windows VM was available — the script is unexecuted
  (PowerShell not present in this sandbox, so not even syntax-checked);
  the "clean Windows 11 VM → install → TUI connects → survives reboot →
  SmartScreen/SHA256 verify" acceptance needs one real VM pass. No
  Authenticode signing (W6 policy: maintainer decision).
