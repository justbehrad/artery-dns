# gui/: the user interfaces

| Path | What it is |
|---|---|
| [`desktop/`](desktop/) | **The desktop app.** `artery-gui` for Windows, Linux and macOS: profiles, one-click connect, resolver scans, rules, system proxy. English and Persian. |
| `artery hud` | **The terminal dashboard**, part of the engine ([`src/hud_tui.blood`](../src/hud_tui.blood)). For servers, SSH and Termux. |
| [`STATUS-CONTRACT.md`](STATUS-CONTRACT.md) | The `status.json` that both of them read. Additions only. |
| [`pulse/`](pulse/) | Where the look of the desktop app comes from: a native Windows preview written in Blood. All its data is **simulated**; it opens no sockets and runs no engine. |
| [`prototype/`](prototype/), [`screenshots/`](screenshots/) | The first terminal dashboard with demo data, kept as teaching material, and its pictures. |
| [`BUILD-GUIDE.md`](BUILD-GUIDE.md), [`ROADMAP-GUI.md`](ROADMAP-GUI.md) ([فارسی](ROADMAP-GUI.fa.md)), [`TUTORIAL-GUI.fa.md`](TUTORIAL-GUI.fa.md) | How the interfaces were planned, and a Persian tutorial for the terminal dashboard. |

There is no Android app. On Android the engine runs in Termux
([guide, Persian](../docs/GUIDE-FA.md)).

## The terminal dashboard

The dashboard is part of the engine, as the `artery hud` subcommand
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
