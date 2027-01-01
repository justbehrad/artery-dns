# gui/ — the GUI track (Windows & Android)

**Start here:** [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md) (فارسی) ·
[`ROADMAP-GUI.md`](ROADMAP-GUI.md) (English contract).

| Path | What it is |
|---|---|
| [`ROADMAP-GUI.md`](ROADMAP-GUI.md) / [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md) | milestones GUI-0…GUI-8, screen inventory, security rules, risks |
| [`prototype/`](prototype/) | **runnable full-screen TUI dashboard in Blood's own `pkg/tui`** — separate Blood package, zero impact on the engine; `blood check && blood test && blood run` |
| [`screenshots/`](screenshots/) | real renders of the prototype (all 4 tabs), produced by the prototype's own `--snapshot` ANSI through a terminal emulator |
| [`TUTORIAL-GUI.fa.md`](TUTORIAL-GUI.fa.md) | Persian tutorial: install the toolchain (Linux/Windows/Termux), build & run the dashboard, how the Elm-style draw/update code works, troubleshooting |

## 60-second demo

```sh
cd gui/prototype
blood check && blood test && blood run   # interactive dashboard (q quits)
blood run -- --snapshot 0                # headless frame -> ANSI (screenshots)
```

Design language, security rules (PSK redaction, offline-only QR) and the
engine seam (status.json contract, GUI-0) live in the roadmap files.
