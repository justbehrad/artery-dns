# artery GUI — complete build guide (for the next agent)

> **This file is the hand-off contract for whoever builds the GUI next.**
> It describes the product, every screen, the theme, the data seams, the
> `artery://` onboarding flow, and the acceptance rules. It complements
> `gui/ROADMAP-GUI.md` (milestones) and `gui/STATUS-CONTRACT.md` (the v1
> data schema) — read all three, plus `docs/ADMIN.md` (the control seam).
> Non-negotiable rule first: **the GUI is a client of the engine.** It never
> links engine code, binds nothing to non-loopback, and a crashed GUI never
> takes the tunnel down — the engine runs headless and keeps working.

---

## 1. What the product looks like (the vision)

artery is a **VPN-like app whose engine hides inside DNS**. The GUI must
feel like a serious VPN product (one big connect state, live throughput,
server health at a glance) with a **visual identity of an artery: deep
arterial red on near-black, like a heartbeat line on a monitor**. Persian
name of the project is شاهرگ — lean into it.

**The one screen that matters (Dashboard):**

```
┌──────────────────────────────────────────────────────────────┐
│  artery ● ESTABLISHED            ▁▂▄▂▁▃▅▃▂▁▂▄▆▄▃▂▁▂▃▅▃▂▁    │
│  ─────────────────────────────────────────────────────────── │
│   12.4 KB/s ↑    48.7 KB/s ↓        uptime 01:23:45          │
│   (up, arterial red)  (down, dim gray)                       │
│                                                              │
│  RESOLVERS (5 alive / 7)                                     │
│  ● tls://9.9.9.9        41 ms  rcode 0  tunnel ✓  mtu 117    │
│  ● 1.1.1.1              38 ms  rcode 0  tunnel ✓  mtu 117    │
│  ● https://dns.ir/…     62 ms  rcode 0  tunnel ✓  mtu 110    │
│  ○ 8.8.8.8              struck (cooldown 12 s)               │
│                                                              │
│  EVENTS                                                      │
│  14:02:11  resolver 8.8.8.8 timed out → failover             │
│  14:01:57  HELLO ok (session 3f2a, key_id 13)                │
│                                                              │
│  [Re-scan (r)]  [Pause (p)]                    tab 1/4 · q   │
└──────────────────────────────────────────────────────────────┘
```

- **State badge is the hero element**: `● ESTABLISHED` pulsing arterial red
  (the pulse is a 2-second cycle driven by `uptime_s % 2` today; the badge
  flips to `○ DOWN` in dim gray when `est` is false). The whole UI must
  make the state readable from across the room.
- **Sparkline** = `samples[120]` from the status contract (downlink bps),
  arterial red line on black.
- **Rates** always visible: up (red) / down (gray), from
  `rates {up_bps, down_bps}`.
- **No PSK anywhere, ever** — the psk fingerprint (8 hex) may appear once in
  a tooltip; a test greps every rendered frame for the full PSK (GUI-1
  acceptance; keep that test green forever).

### Theme tokens (exact, keep consistent everywhere)

| Token | Value (as shipped in `src/hud_tui.blood`) | Use |
|---|---|---|
| `bg` | `ui.tokens.Theme.Dark` base | background |
| `artery.red` | `#E5484D` (`c_accent`) | rates, sparkline, accent dot, badge pulse |
| `artery.red.deep` | `#8A0303` (`c_deep`) | pulse dim phase, quiet red accents |
| `ok` | `#4ade80` | alive resolver, up-rate |
| `bad` | `#f87171` | dead resolver, failing events |
| `warn` | `#fbbf24` | connecting / paused |
| `fg.dim` | `#94a3b8` (`c_quiet`) | secondary text, labels |
| `selection` | `#FCA5A5` (`c_sel`) | selected row tint (arterial, was blue) |

State badge: `● ESTABLISHED` (accent) / `○ CONNECTING` (warn) — never "DOWN".

Typography stays the terminal default (TUI) — no custom fonts in v1. RTL:
the TUI stays LTR (documented honestly); fa strings come from
`src/i18n.blood`; full RTL pass is GUI-7 (Tauri/Compose).

### Platform truth (what ships where — do not oversell)

| Platform | NOW (shipped) | NEXT |
|---|---|---|
| Windows 10/11 | `artery hud` full-screen **TUI** in Windows Terminal (installer creates profile + shortcut + autostart: `scripts/install-hud.ps1`) | GUI-3: **Tauri 2** tray/GUI (Rust + system webview) reading the same status.json + admin socket |
| Android (Termux) | same TUI runs in Termux (`scripts/install-termux.sh`) | GUI-4: **Kotlin/Compose APK** (VPNService + tun2socks → local SOCKS), per `docs/PLAN-ANDROID.md` |
| Linux/macOS | same TUI | tray follows GUI-3 |
| same-language pilot | — | GUI-5: Blood `pkg/ui` spike in `gui/ui-native/`, explicitly allowed to fail (written verdict, never shipped pre-1.0) |

Tauri/Compose are NOT Blood — the *engine and all data seams stay Blood*;
those shells are thin native wrappers, exactly like thefeed's split of
engine (Go) and apps (Kotlin/Swift). Blood `pkg/ui` (GUI-5) is the
same-language track when it matures.

---

## 2. The three data seams (all Blood, all loopback)

1. **status.json (GUI-0, shipped)** — engine writes a v1 snapshot to
   `status_json_path` every `status_json_interval_ms`: `version, est, mode,
   domain, uptime_s, window, rates {up_bps,down_bps}, samples[120],
   events[8], resolvers[]{addr, rtt_ms, rcode, tunnel_ok, max_query, alive},
   rules {default, count}, listeners[], psk_fingerprint (8 hex), pid`.
   Schema is FROZEN — additive fields only. See `gui/STATUS-CONTRACT.md`.
2. **admin socket (D1, shipped)** — loopback JSON control on
   `admin_listen`, token-authenticated (`control_token`), ops: `stats`,
   `psk.list`, `psk.add`, `psk.remove`. The GUI's start/stop, live stats and
   PSK management go through here. Spec: `docs/ADMIN.md`.
3. **config files** — the GUI edits `client.json` / `rules_file` on disk and
   (later milestones) reloads the engine; it never mutates engine memory
   except through the admin ops above.

Rule for every GUI PR: with no config set, the engine's wire behavior is
byte-identical (opt-in only); the GUI reads — it never *requires*.

---

## 3. The `artery://` onboarding flow (design this carefully)

This is how a user gets from "friend sent me a link" to "tunnel up". Borrow
thefeed's UX honesty: **default configs for first-run, one-tap import for
private configs, and never a web QR service.**

1. **First run, nothing configured** → wizard: *Import a config* (primary) →
   *Use a public config* (secondary) → *Manual setup* (advanced, opens
   `artery setup` fields: domain, PSK, resolvers).
2. **Import paths (offline only):**
   - paste an `artery://` link (the base64url payload is AEAD-protected;
     `artery import` decodes it — reuse, never re-implement),
   - scan a QR **offline** (zxing-embedded on Android; `zbar`/local decode on
     desktop — a QR containing a PSK pasted into a web generator is a
     credential leak; this policy is non-negotiable and documented in the
     README),
   - open a `client.json` file.
3. **After import**: validate exactly like the engine does (startup
   validation errors are shown verbatim — the exact max `query_payload`
   message is a feature, not a failure), then offer **scan now** so the
   resolver table is real before the first connect.
4. **Share back**: export → print `artery://…` + *local* QR render
   instructions (`qrencode -t ANSIUTF8`) — never an online QR image service.
5. **Public configs** (thefeed pattern): ship a curated default list of
   public configs (the `blackout/whitelist/public` presets from
   `src/resolvers_ir.blood` are the seed) so the app is useful in one tap —
   plus the shared **resolver bank**: one scanner-run list reused across
   configs (thefeed's Resolver Bank concept maps 1:1 to our
   `history_file`/`resolvers.json`).

## 4. Screen inventory + data source (keep in sync with gui/ROADMAP-GUI §2)

| Screen | Data | Status |
|---|---|---|
| Dashboard (badge, rates, sparkline, events) | status.json | **TUI shipped** |
| Resolver health (rtt/rcode/tunnel/mtu/alive + scan now) | status.json + `scan --save` | **TUI shipped** (read-only) |
| Rules (first-match-wins list, read-only in TUI) | `rules_file` | TUI shipped |
| Log tail (events ring, PSK auto-redacted) | status.json `events[]` | **TUI shipped** |
| Import (artery:// paste / offline QR / file) | `artery import` | **build next (GUI-3/4 first screen)** |
| Settings (mode, budgets, pacing, lang, status path) | `client.json` | build next |
| PSK manager (list/add/remove via admin ops; names + key_id only) | admin socket | build next |
| Onboarding wizard | `artery setup` | later |
| Diagnostics (`artery doctor`, scan report) | scan/check | later |

## 5. Acceptance rules (every GUI PR, copied from the repo contracts)

1. Gate: `blood check && blood lint && blood test --engine vm` green; new
   lint findings in your diff = fix them (72 advice findings are baseline).
2. PSK never rendered/logged/exported implicitly — the grep-the-frame test
   stays and gains a case per new screen.
3. Default-off: absent config keys → byte-identical engine behavior.
4. GUI crash ≠ tunnel crash: the GUI is a separate process reading
   status.json / admin socket only.
5. No telemetry, no auto-update execution, no non-loopback binds.
6. Wire protocol untouched; PROTOCOL.md only if (never) wire changes.
7. Honest changelog: what is script/docs-only vs tested (no Windows VM /
   Android SDK in this sandbox — CI runs the native gates).

---

## 6. `client.json` — the fields a GUI must be able to show/edit

The GUI edits config files and runs engine validation — it NEVER re-implements
validation. Full annotated file: `examples/client.json`; the GUI-relevant rows:

| field | UI control | notes |
|---|---|---|
| `domain` | display | read-only in the GUI |
| `psk` / `psks` | fingerprint only (8 hex) / import-only | full PSK never editable or rendered |
| `resolvers` | list editor + presets | `ip`, `ip:port`, `udp://`, `tcp://`, `tls://`, `https://` entries |
| `mode` | segmented | failover / roundrobin / mirror / aggregate |
| `query_payload` / `down_payload` | number inputs | errors come from engine budget validation, verbatim |
| `socks_listen` / `http_listen` / `dns_listen` | text + toggles | warn on non-loopback (i18n string exists) |
| `rules_file` | file picker + Rules screen | |
| `pacing` / `pad_pow2` / `edns_pad` / `compress` | toggles | stealth group |
| `poll_ms` / `timeout_ms` / `rto_min_ms` / `rto_max_ms` / `window` | advanced (collapsed) | |
| `dial_timeout_ms` | advanced | server knob, validated 100..60000 |
| `tls_sni_override` | advanced text | validated like `sni_override_ok` — reuse, don't re-implement |
| `status_json_path` / `status_json_interval_ms` | advanced | GUI-0 seam; default "" = zero writes |
| `lang` | en/fa segmented | re-renders all strings |

## 7. Pitfalls already paid for (read before writing GUI code)

- **Blood traps**: integer overflow and `str` byte-slicing mid-codepoint
  (`utf8_boundary`) — two real crash families in the engine came from exactly
  this (audit N-11/N-13). Engine-derived strings in the UI go through
  `terminal.sanitize` / `text_untrusted`, never raw slices.
- **tui tables**: `v.text` cells inside a `v.row` drift; use `v.rich` +
  `pad_to` spans (see the prototype's resolvers table), and `clip()` long
  strings so side-by-side panels never overlap. Side-by-side panels need
  explicit widths — prefer stacked single-column at 100×32.
- **caps/grants authority**: `blood pkg add X --dry-run` prints the exact
  `Dep`/`Grant` lines to paste; run `blood pkg lock` after manifest edits.
- **The dial-completion regression** (fixed twice now — see CHANGELOG):
  engine seams like the status writer are opt-in, log-only-on-failure, and
  never gate the data path. Keep it that way.
- **Tests**: `TestApp` frame tests execute natively in CI (the VM refuses
  host effects); keep pure logic tests VM-runnable so the gate stays fast.
