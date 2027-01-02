# Artery desktop · Blood UI preview

Standalone Windows x64 interface. All data, connection states, routing rules and resolver choices are simulated in memory. The app does not open sockets, read client profiles or start the engine.

Run from this directory with Blood 0.0.30 and its native Windows build tools.

```powershell
blood check
blood test --engine vm
blood build -o Artery.exe
.\Artery.exe
```

Keep `heart.png` next to the executable. Use 1–5 for the five views, Tab and Shift+Tab to move, Enter or Space to activate and Escape to return home. Settings lets you disable the heartbeat. Run `Artery.exe --snapshot` in a scratch directory to write the logo and six PNG previews.

For integration, start at `model.blood` (demo state, clock and sample data) and [the v1 contract](../STATUS-CONTRACT.md). Keep the engine independent of the window. `identity.blood` draws the shared mark and pulse. The heart illustration was generated for this project.
