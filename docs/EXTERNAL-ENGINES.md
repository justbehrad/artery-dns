# External engines: MasterDnsVPN integration, WhiteDNS boundary

Checked 2027-01-02 against the public GitHub repositories. This page is the
record of what artery may reuse, what it must not copy, and how the desktop
GUI (`gui/desktop/`) connects the pieces. It is a licensing and architecture
note, not an endorsement of any third-party binary: download engines only
from their official repositories and verify checksums where published.

## What was checked

| Project | Repository | Licence | What it is |
|---|---|---|---|
| MasterDnsVPN ("MasterDNS") | <https://github.com/masterking32/MasterDnsVPN> | MIT | Go DNS tunnel: multi-resolver routing + duplication, ARQ, AES/ChaCha20/XOR, SOCKS5 client, `client_config.toml` + `client_resolvers.txt` |
| WhiteDNS Desktop | <https://github.com/WhiteDNS/WhiteDNS-Desktop> | **Source-available proprietary** | Desktop shell (Wails) over several engines (MasterDNS, CottenDNS, StormDNS, Soar) with profiles, resolver scanner, managed system proxy, subscriptions |

## The WhiteDNS boundary (hard rule)

WhiteDNS is **not open source**. Its licence permits viewing the source for
transparency, security review, learning, and contributing to the official
project only. It forbids copying or redistributing the software in whole or
part, and forbids using its source code, UI, assets, or configuration format
to create another app, fork, clone, or derivative product, as well as reusing
its name, logo, or visual identity, without prior written permission.

Therefore artery:

- copies **no** WhiteDNS code, UI, assets, branding, or config format;
- does not vendor, repackage, or redistribute WhiteDNS binaries or installers;
- builds its own GUI (`gui/desktop/`, original code and design) around
  artery's own status contract (`gui/STATUS-CONTRACT.md`);
- treats generic, independently implemented ideas that artery already had on
  its roadmap — connection profiles, a resolver scanner, live status,
  a managed system proxy that is restored on disconnect — as its own work,
  implemented from artery's existing CLI (`scan`, `hud`, `client`) rather
  than from WhiteDNS sources.

Anyone who wants WhiteDNS itself should install it from its official
repository. Artery neither bundles nor replaces it.

## MasterDnsVPN integration (MIT, sidecar only)

MasterDnsVPN is MIT-licensed (© 2026 Amin Mahmoudi). Artery does not fork or
vendor its Go code either; the GUI integrates it the same way it integrates
the artery engine — as an **external sidecar process** the user supplies:

1. The user downloads the MasterDnsVPN client from the official repository
   and places it beside `artery-gui` (or points the GUI at it).
2. A profile with `engine: "masterdns"` makes the GUI generate
   `client_config.toml` and `client_resolvers.txt` in the GUI data directory
   from the profile (domains, encryption key, SOCKS listen port, resolvers,
   preset), then spawn:
   `masterdns-client -config client_config.toml -resolvers client_resolvers.txt`
   (binary names `masterdns-client`, `MasterDnsVPN_Client*` and the `.exe`
   forms are recognised).
3. Presets map to documented upstream knobs only: `survival` raises
   `PACKET_DUPLICATION_COUNT`/`SETUP_PACKET_DUPLICATION_COUNT` and keeps
   resolver recheck/auto-disable on; `speed` lowers duplication. Encryption
   defaults to AES-256-GCM (`DATA_ENCRYPTION_METHOD = 5`); XOR/none are not
   offered by the GUI.
4. Stopping in the GUI kills only the child process the GUI started. The GUI
   never signals processes it did not spawn.

Attribution: MasterDnsVPN © 2026 Amin Mahmoudi, MIT licence, upstream at the
repository above. If artery ever vendors MasterDnsVPN code or binaries, the
MIT copyright and permission notices must ship with them; the current
sidecar design avoids that obligation by not redistributing it.

## GUI security rules (apply to both engines)

- The GUI HTTP server binds **127.0.0.1 only** and rejects requests whose
  `Host` is not loopback; state-changing requests require a per-run random
  token embedded in the served page (CSRF defence) — see `gui/desktop/`.
- Profile keys (artery PSK / MasterDnsVPN encryption key) are write-only
  through the API: the GUI reports `has_key`, never the key itself, and keys
  are never rendered in the page, logged, or included in exports.
- Generated config files live in the GUI data directory; the GUI never
  overwrites an existing hand-written `client.json` outside that directory.
- A crashed or closed GUI never takes a tunnel down: engines are independent
  child processes, and artery's own `status.json` contract is read-only for
  the GUI.
