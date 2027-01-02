# gui/ — the GUI track (Windows & Android)

**Start here:** [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md) (فارسی) ·
[`ROADMAP-GUI.md`](ROADMAP-GUI.md) (English contract).

| Path | What it is |
|---|---|
| [`ROADMAP-GUI.md`](ROADMAP-GUI.md) / [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md) | milestones GUI-0…GUI-8, screen inventory, security rules, risks |
| [`STATUS-CONTRACT.md`](STATUS-CONTRACT.md) | **the GUI-0 status.json v1 schema (frozen)** — every field, type, unit, writer/reader, additive-only policy |
| [`desktop/`](desktop/) | **artery-gui** — easy desktop GUI (profiles, one-click connect, live status, optional MasterDnsVPN sidecar); std-only Rust, loopback-only page |
| [`prototype/`](prototype/) | the original standalone pkg/tui dashboard (4 tabs, demo data) — kept as the *teaching artifact / design reference*; `blood check && blood test && blood run` |
| [`screenshots/`](screenshots/) | real renders of the prototype (all 4 tabs), produced by the prototype's own `--snapshot` ANSI through a terminal emulator — still the **layout design spec** |
| [`TUTORIAL-GUI.fa.md`](TUTORIAL-GUI.fa.md) | Persian tutorial: install the toolchain (Linux/Windows/Termux), build & run the dashboard, how the Elm-style draw/update code works, troubleshooting |

## Where the TUI actually ships (GUI-1)

The dashboard **moved into the engine** as the `artery hud` subcommand
(`src/hud_tui.blood`) and renders the REAL `status.json` written by the
client engine (GUI-0, `src/status.blood`) — no demo data:

```sh
artery client --config client.json --status-json ~/.artery/status.json
artery hud --config client.json          # full-screen dashboard (1-4/↑↓/r/p/q)
artery hud --snapshot 0                  # one headless frame -> ANSI (tests)
```

### Architecture decision: engine module, not workspace member

The roadmap allowed "move into the engine" or "workspace member depending on
the engine crate". We **moved it into the engine package**:

- `package.blood` now carries the `tui` / `terminal` / `ui.tokens` deps
  (same pinned commits as `gui/prototype/package.lock`), so ONE build
  produces the tunnel binary AND its dashboard — `artery hud` ships in the
  same `artery.exe`/binary as the client, no second artifact to distribute.
- The terminal/ffi layers are provided only inside the `hud` dispatch in
  `main.blood` (the same pattern as the client's TLS layers); the tunnel
  commands never link them at runtime, and a dead HUD can never affect a
  running client (the HUD is a read-only client of status.json).
- `gui/prototype` stays as the standalone, demo-data twin for learning and
  design iteration (the tutorial walks through it); it still checks/tests
  green on its own. Do not extend both — extend `src/hud_tui.blood`.
- Test strategy: pure mapping/redaction tests run in the VM gate; the
  TestApp frame tests (including the **PSK-not-on-screen acceptance test**)
  execute natively in CI (the VM refuses host effects — same idiom as the
  scan.blood filesystem tests).

Design language, security rules (PSK redaction, offline-only QR) and the
engine seam live in the roadmap files. The arterial-red theme (deep red
accents on near-black, dim gray text) is defined in `src/hud_tui.blood`'s
palette block; `gui/screenshots/` remains the layout reference.
