# GUI build spec — the handoff document for the next contributor/agent

> **نسخهٔ فارسی خلاصه:** این فایل «قراردادِ» کامل GUI پروژه است. هر ایجنت/مشارکت‌کننده‌ای
> که قرار است روی GUI artery کار کند، فقط از همین فایل شروع می‌کند. همهٔ قالب‌های داده
> (از جمله فرمت دقیق `artery://`)، همهٔ صفحه‌ها با طرح سیمی، قواعد امنیتی، روش build و
> معیار پذیرش اینجاست. نسخهٔ کامل فارسی همان مضمون در `gui/ROADMAP-GUI.fa.md` است؛
> نقشهٔ مایل‌استون در `gui/ROADMAP-GUI.md`؛ آموزش اجرا در `gui/TUTORIAL-GUI.fa.md`.
>
> **وضعیت امروز:** داشبورد TUI قابل‌اجرا در `gui/prototype` (۴ تبه، ۵ تست سبز، اسکرین‌شات‌ها
> در `gui/screenshots/`). قدم بعدی = GUI-0 (قرارداد status.json) و GUI-1 (اتصال دادهٔ واقعی).
>
> **دو قانون مطلق:**
> 1. هیچ چیزی در `src/`، `main.blood`، `docs/` و `package.blood` ریشه را نشکن — GUI یک
>    پکیج/اپ جدا است و فقط از قراردادهای §3 با موتور حرف می‌زند. بعد از هر تغییر:
>    `blood check && blood lint && blood test` ریشه باید سبز بماند (CI سه‌OS اجرا می‌شود).
> 2. PSK هرگز روی صفحه کامل نمایش داده نمی‌شود، لاگ نمی‌شود، و QR آن **فقط آفلاین**
>    دیکود/ساخته می‌شود (هیچ سرویس وب QR، هرگز — لینک شامل PSK است).

---

## 1. What the product must feel like (the thefeed benchmark)

The reference experience is [thefeed](https://github.com/sartoopjj/thefeed) —
the sibling DNS-transport project. Steal its UX virtues, not its code:

| thefeed technique | artery equivalent we commit to |
|---|---|
| Bottom-nav app with **Feed / Chat / Telegram** tabs | nav with **Dashboard / Resolvers / Rules / Logs** (+ Settings; Android phase 2 adds Doctor) |
| **Config import flow**: Settings → Configs, incl. built-in defaults + paste-import | Import screen: paste `artery://…` / scan an offline QR image / open `client.json`; plus the embedded resolver-bank presets |
| Custom **`thefeed://` import URI** carrying domain+key | our **`artery://`** URI (exact format in §3.1) shown prominently in Share and Import |
| **Resolver Bank tab** with per-resolver scoring + Scanner | Resolvers tab: health table from `scan --save` data + "rescan" action + bank presets (`blackout`/`whitelist`/`public`) |
| **Live DNS query log** screen | Logs tab (PSK-redacted tail) |
| 8-image screenshot table in README | same: real screenshots in `gui/screenshots/`, README embeds them |
| Multilingual (fa/en) docs and strings | `en`/`fa` everywhere; fa RTL in GUI frameworks, LTR TUI (documented honestly) |
| Honest tone (breakage caveats as blockquotes) | same honesty: rates are KB/s, tunnels are slow, GUI never hides engine limits |

Non-goals (do NOT copy): web QR generation, auto-updaters, telemetry — see §2.

## 2. Ground rules (non-negotiable, test-enforced)

1. **Isolation** — GUI work lives in `gui/` (+ `android/`, `desktop/` dirs when
   those milestones start). The engine package is untouchable; a PR that
   changes `src/`/`main.blood`/root `package.blood` needs a separate, explicit
   justification.
2. **PSK hygiene** — render at most the 8-hex `psk_fingerprint`; share/export
   paths grep-and-redact the PSK from logs before display or `ACTION_SEND`;
   import accepts full PSK only through explicit user action.
3. **Offline-only QR** — import decodes QR **images** locally (zxing /
   qrencode); export prints `qrencode -t ANSIUTF8 "<link>"` instructions.
   Any network call to a QR service is a release blocker.
4. **GUI never owns the tunnel** — the engine runs headless; the GUI is a
   client of the loopback status contract. Closing/killing the GUI must leave
   the tunnel up (test it).
5. **No telemetry, no auto-update execution** (SECURITY.md policy).
6. **Every UI string ships in `en` and `fa`.** TUI: Latin UI strings + fa docs
   (no RTL in a cell grid). Tauri/Compose: real RTL.
7. **CI green per commit** — engine `check/lint/test` on 3 OSes; GUI package
   adds its own tests (see §7).

## 3. Data contracts (exact — implement against these, not against vibes)

### 3.1 `artery://` share link (source of truth: `src/config.blood:577-620`)

```
artery://<base64url_nopad( UTF-8( JSON ) )>
```

The JSON is the `ShareConfig` struct — field order/names fixed by
`@derive(std.Json)`:

```json
{
  "v": 2,
  "domain": "t.yourdomain.com",
  "psk": "<base64-nopad of the 32-byte PSK — the ONLY secret in the link>",
  "resolvers": ["1.1.1.1:53", "tcp://9.9.9.9:53", "tls://dns.quad9.net:853", "https://cloudflare-dns.com/dns-query"],
  "mode": "failover",
  "note": "human label, may be empty",
  "tls_sni_override": "decoy SNI, optional (C2); older links omit it → decode as off"
}
```

- encode: `artery.config.encode_share` → `std.json.encode<ShareConfig>` →
  `b64url_encode` (URL-safe, **no padding**) → prefix `artery://`.
- decode: `artery.config.decode_share` → base64url-decode → strict UTF-8 →
  `std.json.decode<ShareConfig>`; **any** structural failure = `.None` = show
  "bad link" and abort. After decode, the normal `config.validate_*` runs —
  the UI must surface validation errors verbatim (they are already localized).
- Import must support: full link with scheme, link pasted with surrounding
  whitespace/quotes (trim them), and `--out -` style stdout parity.
- **Never** send the link anywhere but the local QR encoder.

### 3.2 `status.json` v1 — the GUI-0 contract (to be implemented, then frozen)

The engine writes this (loopback file/pipe first, socket later per roadmap
Track D1). GUIs parse it; nothing else. Additive-only evolution after freeze.

```json
{
  "schema": 1,
  "pid": 12345,
  "version": "2.2.0",
  "est": true,
  "mode": "failover",
  "domain": "t.yourdomain.com",
  "uptime_s": 4360,
  "window": 32,
  "rates": { "up_bps": 214, "down_bps": 1867 },
  "samples": [0, 820, 1240, 980],
  "events": [ { "kind": "failover", "detail": "8.8.8.8:53 -> 1.1.1.1:53", "at_ns": 1719999999000000000 } ],
  "resolvers": [ { "addr": "1.1.1.1:53", "rtt_ms": 42, "rcode": 3, "tunnel_ok": true, "max_query": 117, "alive": true } ],
  "rules": { "default": "tunnel", "count": 5 },
  "listeners": [ { "kind": "socks5", "addr": "127.0.0.1:1080" }, { "kind": "dnsfwd", "addr": "127.0.0.1:5354" } ],
  "psk_fingerprint": "a1b2c3d4",
  "lang": "en"
}
```

Field semantics come straight from `src/hud.blood` (`samples` = per-second
downlink deltas ring of 120; `events` = ring of 8) and `artery scan` output
shape (`resolvers[]`). `psk_fingerprint` = first 8 hex of
`blake2b_keyed(psk, "artery/v2/keyid")` — display only, never the PSK.
Writer requirements: atomic write (tmp + rename), ≤ 1 Hz cadence, missing
file = engine not running (GUI shows "engine offline" state, never errors).

### 3.3 `client.json` fields the UI must be able to show/edit

Read/write via the engine's own validation (`config.validate_*`) — the UI
never invents validation. Minimum set for GUI settings screens
(full table: README §Configuration / `examples/client.json`):

| field | UI control | notes |
|---|---|---|
| `domain`, `psk`/`psks` | display (psk → fingerprint) / import-only | psk never editable as free text in the GUI |
| `resolvers` | list editor + bank presets | schemes `ip`, `ip:port`, `udp://`, `tcp://`, `tls://`, `https://` |
| `mode` | segmented: failover/roundrobin/mirror/aggregate | |
| `query_payload` / `down_payload` | number inputs | validate against the domain's QNAME budget (`scan` prints `max_query`); error text comes from the engine |
| `socks_listen` / `http_listen` / `dns_listen` | text + enable toggles | loopback default; warn (existing i18n string) on non-loopback |
| `rules_file` | file picker + "edit rules" → Rules screen | |
| `pacing` / `pad_pow2` / `edns_pad` / `compress` | toggles | stealth group |
| `poll_ms` / `timeout_ms` / `rto_min/max_ms` / `window` | "advanced" collapsed group | |
| `lang` | en/fa segmented | re-renders all strings |
| `dial_timeout_ms`, `tls_sni_override` | advanced (new in wave PR #1) | sni_override input is validated live by `sni_override_ok` semantics — reuse, don't re-implement |

### 3.4 `rules_file` + `resolvers.json`

- `rules_file` JSON: `{"default":"tunnel","rules":[{"kind":"domain-suffix|domain|ip-cidr","value":"...","action":"direct|tunnel"}]}`
  — first match wins; unknown entries are dropped by the engine, the UI must
  show them as "invalid (will be ignored)" instead of hiding them silently.
- `resolvers.json` = `artery scan --save` output; seeds `history_file`. The
  Resolvers screen renders exactly these columns (addr/rtt/rcode/tunnel/
  max_query) and offers "rescan" (GUI-1: shells `artery scan --save` or,
  later, control-socket call — never reimplements probing).

### 3.5 HUD mapping (today's demo data → tomorrow's real data)

`gui/prototype/main.blood` `demo_state()` mirrors `src/hud.blood`
(`HudState.samples/events` rings) 1:1. GUI-1 deletes `demo_state()` and feeds
`State` from `status.json` (§3.2). The `sparkline`/`rate_str` helpers are
already algorithm-identical to `artery.hud` — keep them in sync (they are
test-pinned).

## 4. Screen specs (all platforms share this inventory)

Wireframes below are the TUI (what exists) and the Android tray/nav layout
(what to build). Windows tray uses the same screens in a 380×640 window +
menu bar.

### 4.1 Dashboard (default tab)

```
┌──────────────────────────────────────────────────────────┐
│ [1 Dashboard] [2 Resolvers] [3 Rules] [4 Logs]           │  ← nav (Android: bottom bar)
├──────────────────────────────────────────────────────────┤
│ TUNNEL                                                   │
│ ● ESTABLISHED · failover · up 1h12m        [pause (p)]   │  ← green dot; amber "CONNECTING" while est=false
│ domain t.yourdomain.com   cwnd 32 (AIMD)   psks 2        │
│ ↓ 1.8KB/s  ↑ 214B/s                                      │
│ ▁▂▃▄▅▆▇█▇▅▃▂▁▁▂▄...   (120 s downlink ring)              │
├──────────────────────────────────────────────────────────┤
│ EVENTS                                                   │
│ 9m    failover    8.8.8.8:53 -> 1.1.1.1:53 (3 silent)    │  ← newest 5; kind colors: est/open=green,
│ 2m    stream-open socks5 127.0.0.1:40212 -> g…:443       │    failover/error=red, rest=cyan
├──────────────────────────────────────────────────────────┤
│ RESOLVER POOL (top 4 of 10)                              │
│ 8.8.8.8:53            38ms    ● alive                    │
├──────────────────────────────────────────────────────────┤
│ artery v2.2 · t.yourdomain.com · failover    hud v0.1.0  │  ← status bar (Android: banner + notif)
│ 1-4 tab · ↑↓ select · r rescan · p pause · q quit        │
└──────────────────────────────────────────────────────────┘
```

States: **offline** (no status.json → all gray, "engine offline — start
`artery client`"), **connecting** (est=false, amber), **established** (green),
**paused** (banner `PAUSED`, pause button becomes "resume"). Empty events →
"no events yet". Acceptance: renders within 1 s of data; kind-color mapping
matches §3.2; paused state reachable from keyboard AND button.

### 4.2 Resolvers (health + scanner)

Full table (all rows, not top-4): columns RESOLVER / RTT / RCODE / TUNNEL /
MAX_Q / STATE; `>` cursor + selection highlight; dead = red dot, alive =
green, `tunnel_ok=false` red "no". Footer: `(r) rescan pool` button + the
honest hint `keep query_payload <= smallest max_query (117)`. Sort by RTT
(ascending) with dead last. Android phase 2 adds the bank presets row
(`blackout` / `whitelist` / `public` — embedded 754-entry bank) and a
"scan now" progress state. Acceptance: selection survives rescan; rescan
button disabled while engine offline.

### 4.3 Rules (read-only now, editor in GUI-3/6)

Header KIND/VALUE/ACTION; first-match-wins order preserved; action badges
DIRECT (amber) / TUNNEL (green); panel "DEFAULT + LISTENERS" (default action,
socks5/http/dnsfwd addresses). Editor requirements (later): add/remove/reorder
rows, kind dropdown, validation identical to `parse_rules_text` (unknown
kind/action → red inline "will be ignored"), save → `rules_file` → engine
reload via control socket (D1). Acceptance: displayed order == file order.

### 4.4 Logs

Rows: time (10) · level badge (7, colored: error=red, warn=amber,
info=cyan) · message. Follow-tail by default; pause on scroll-up; "share"
button runs the redaction pass (§2 rule 2) then the platform share sheet.
Acceptance: a log line containing the literal PSK string must be impossible
to export (test greps the export payload).

### 4.5 Import / Share (`artery://`)

Import flow (one screen, three sources):
1. **Paste** — clipboard → trim → `decode_share` → `validate_*` → preview
   card (`domain`, mode, resolver count, fingerprint, note) → "save as
   client.json" → engine restart hint.
2. **QR image** — pick/screenshot → decode locally → same pipeline. Camera
   scan (Android) uses zxing-embedded, still offline decode.
3. **File** — `client.json` open + validate.
Failure states (all localized): bad base64 / bad JSON / validation error
(engine's message verbatim) / version `v` != 2 → "unsupported link version".

Share flow: from Settings — build link from current config (`encode_share`
semantics: domain+psk+resolvers+mode+note+sni_override), show **fingerprint
+ link length**, never render the PSK; "copy link"; "QR…" prints/renders
offline instructions (`qrencode -t ANSIUTF8 "<link>"`) with the leak
warning text from `i18n.share.qr.warning`.

### 4.6 Settings

Groups: **Proxy** (listeners, PAC hint), **Tunnel** (mode, budgets, advanced
collapsed), **Stealth** (pacing, pad_pow2, edns_pad, compress, sni_override),
**Language** (en/fa), **About** (version, fingerprint, docs links). Save =
write client.json through engine validation; unsaved-changes guard; nothing
saves while the engine holds the file open (control socket in D1 fixes the
restart dance — until then show "restart client to apply").

### 4.7 Onboarding wizard (post-MVP, GUI-3/6)

Steps mirror `artery setup`: domain → PSK (generate/import) → resolver pick
(bank presets) → DNS-records instructions (A + NS) with copy buttons →
summary → writes server.json/client.json. The wizard calls the engine's
setup logic (or shells `artery setup --yes` flags) — **never** re-implements
record math.

### 4.8 Diagnostics (`artery doctor`)

One screen: version, last scan age, battery-optimization state (Android),
listeners bound, last watchdog/failover counters, "copy report" (PSK-
redacted). Maps PLAN-ANDROID A1.2.

## 5. Platform playbooks

### 5.1 TUI (ship first — extend `gui/prototype`)

- Stack: Blood 0.0.30 + `pkg/tui` + `pkg/terminal` (+ `ui.tokens`). Elm-style
  `draw(s, v)` / `update(s, msg) -> Action` / `on_event(s, ev) -> Action`;
  kits: `tabs`, `panel`, `status_bar`, `key_hints`; theme `ui.tokens.Theme.Dark`.
- **GUI-1 wiring:** replace `demo_state()` with a loader that reads §3.2
  status.json (poll ~1 Hz via `tui` wake channel; on read failure show the
  offline state). Keep `--snapshot N` golden mode and extend tests to assert
  real-field rendering.
- Layout lessons already paid for (do not re-learn): single-column stacked
  panels; tables as `v.rich` + `pad_to` spans (cells align; `v.text` cells in
  a row do NOT); `clip()` long strings before spans; keyboard map 1-4/↑↓/r/p/q;
  `terminal.sanitize` for any engine-derived string.
- Run: `cd gui/prototype && blood check && blood test && blood run`
  (`--snapshot 0..3` for headless frames). Windows: Windows Terminal profile
  + `shell:startup` autostart (GUI-2, `install.ps1`).

### 5.2 Windows tray/GUI (Tauri 2, GUI-3)

- Tauri sidecar = `artery.exe client --config client.json --hud`; UI reads
  status.json (fs watch) and talks to the engine only through it (control
  socket when D1 lands). Screens = §4 inventory in a 380×640 window; tray
  menu: Show, Pause/Resume, Rescan, Quit-UI (not Quit-engine), tooltip =
  one-line HUD text.
- Screenshots in `gui/screenshots/` are the design spec — match colors
  (§6), tab names, and wording; fa strings from `src/i18n.blood` keys.
- Packaging: NSIS/MSI via tauri bundler; SHA256SUMS; self-signed
  Authenticode recipe (docs/PLAN-WINDOWS W6); no winget until real signing.

### 5.3 Android (Compose + VPNService, GUI-4) — implements PLAN-ANDROID A2/A3

- Engine first (R-1): verify Blood → `aarch64-linux-android` (NDK clang); if
  not, static musl binary shipped in the APK. Timebox one week, written
  verdict before any UI code.
- App skeleton: single-activity Compose, bottom nav **Dashboard / Resolvers /
  Rules / Logs** (+ Settings), VPNService + tun2socks sidecar to the local
  SOCKS listener, foreground notification mirrors the one-line HUD,
  `START_STICKY`, battery-optimization exemption prompt on first start.
- Import/Share exactly per §4.5 (zxing-embedded offline). Logs share button
  redacts first. Per-app split (`addAllowedApplication`) in GUI-6.
- Acceptance = docs/PLAN-ANDROID A5 checklist verbatim.

## 6. Theming + i18n

Palette (from `gui/prototype`, keep it the product theme):

| token | hex | use |
|---|---|---|
| ok | `#4ade80` | established, alive, TUNNEL |
| bad | `#f87171` | dead, failover/error events |
| warn | `#fbbf24` | connecting, paused, DIRECT rules |
| accent | `#67e8f9` | rates, RTT, info logs |
| quiet | `#94a3b8` | labels, details |
| selection | `#93c5fd` | selected row foreground |
| base | `#0f172a` | background (ui.tokens.Theme.Dark) |

i18n: engine strings already live in `src/i18n.blood` (`--lang fa`) — reuse
the same keys in GUIs; new GUI-only strings get a `gui/i18n.{en,fa}.json`
mirror with the same key names. fa = RTL in Tauri/Compose; TUI stays LTR
(honest note in docs). Numbers/units: keep `rate_str` integer formatting.

## 7. Definition of done (every PR)

1. Root engine: `blood check && blood lint && blood test` green (CI 3 OSes).
2. GUI package: `blood check && blood test` green; **new behavior → new
   test** (TestApp `contains` render tests, like the 5 existing ones).
3. Every user-visible string exists in en AND fa.
4. PSK-redaction test passes for every new surface that can show a log or
   export data.
5. Screenshots updated (`--snapshot`) for any visual change; README table
   re-embedded.
6. Offline-only QR + no-telemetry rules hold (grep review).
7. `gui/screenshots/` + this spec updated if a contract changed.

## 8. Order of work (from here)

1. **GUI-0** status.json writer + freeze §3.2 (engine-side, small, additive;
   coordinate in `gui/STATUS-CONTRACT.md`).
2. **GUI-1** TUI live wiring (delete demo data) + `artery hud` subcommand.
3. **GUI-2** Windows distribution of the TUI (install.ps1, autostart).
4. **GUI-3** Tauri tray (screens per §4), then **GUI-4** Android phase 1.
5. `pkg/ui` native pilot (GUI-5) — spike with a written verdict, not shipping.

Full milestone details + risk register: `gui/ROADMAP-GUI.md` (en) /
`gui/ROADMAP-GUI.fa.md` (fa). Build/run tutorial: `gui/TUTORIAL-GUI.fa.md`.
Audit context (why the engine seams look the way they do): `docs/AUDIT.md`,
`audit/AUDIT-SECOND-PASS-2027-01-02.md`.

## 9. Pitfalls already paid for (read before coding)

- **Blood traps on integer overflow** and `str` byte-slicing mid-codepoint
  (`utf8_boundary`) — two crash families in the engine came exactly from
  this (see audit N-11/N-13). For UI text from the engine: `terminal.sanitize`
  / `text_untrusted`, never raw slices.
- **`v.text` cells inside a `v.row` do not keep column alignment** — use
  `v.rich` + `pad_to` spans for tables (the resolvers table learned this the
  hard way; see `gui/prototype/main.blood` `draw_resolvers`).
- Side-by-side panels overlap unless each gets an explicit width — prefer
  stacked single-column panels at 100×32.
- `caps`/`grants` authority: `blood pkg add X --dry-run` prints the exact
  `Dep`/`Grant` lines to paste; `blood pkg lock` after manifest edits.
- Tests run in `tui.TestApp` (no terminal needed); native engine needs
  Clang 16+ (`BLOOD_CC=...` works); CI installs the toolchain per-commit —
  keep commits small so a red CI is attributable.
- The user's `README.fa.md` / `docs/GUIDE-FA.md` audiences are non-technical:
  any GUI milestone that changes quick-start steps must update those files
  in the same PR.
