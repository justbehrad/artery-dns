# artery for Windows — installer

`artery-setup.exe` installs the artery client **per-user, no admin**:

- installs to `%LOCALAPPDATA%\Programs\artery`
- writes `client.json` (an existing one is **never** overwritten — it holds
  your PSK), with `status_json_path` set so the HUD works out of the box
- Start-Menu shortcuts: **Artery Client**, **Artery HUD**, **Artery
  Uninstall**; Desktop shortcut for the HUD
- autostart on login (opt out with `--no-autostart`)
- optional Windows system proxy → local HTTP listener (`--system-proxy`),
  removed again on uninstall
- leaves a copy of itself in the install dir as the uninstaller

## Use

```bat
artery-setup.exe --domain t.yourdomain.com --psk <PSK> --lang fa
```

No flags: it prompts for domain + PSK. Pressing Enter installs a template
`client.json` to edit later. Silent / scripted:

```bat
artery-setup.exe --silent --domain t.yourdomain.com --psk <PSK> --no-autostart
artery-setup.exe --uninstall          :: keeps client.json
artery-setup.exe --uninstall --purge  :: deletes client.json too
```

Then start **Artery Client**, open **Artery HUD**, and point apps at
SOCKS5 `127.0.0.1:1080` or HTTP proxy `127.0.0.1:8080`. Check which
resolvers actually carry the tunnel on your network with the installed
`artery-scan.cmd` (`artery scan --config client.json`).

## Where the engine comes from

1. `--exe <path>` if given;
2. an `artery.exe` beside the installer;
3. the engine **embedded** in release builds — single file, fully offline;
4. otherwise it downloads `artery-windows-x86_64.exe` from GitHub Releases
   and verifies it against the release `SHA256SUMS.txt` before installing.
   No checksum match → nothing is installed (fail-closed).

The binary is unsigned, so SmartScreen may warn on first run: verify the
SHA-256 against the release page, then *More info → Run anyway*.

## Build

```bat
:: bootstrapper (small; downloads + verifies the engine)
cargo build --release --target x86_64-pc-windows-gnu

:: single-file offline installer with the engine embedded (release CI)
set ARTERY_EMBED_EXE=path\to\artery.exe
cargo build --release --target x86_64-pc-windows-gnu
```

Std-only Rust, no dependencies; SHA-256 is implemented in `src/sha256.rs`
and pinned by FIPS test vectors (`cargo test`).

## فارسی

نصبی ویندوز بدون نیاز به دسترسی مدیر نصب می‌شود. با دادن دامنه و کلید،
پیکربندی آماده ساخته می‌شود؛ بدون آن‌ها قالب پیکربندی نصب می‌شود تا بعداً
ویرایش شود. پیکربندی موجود هرگز بازنویسی نمی‌شود. حذف نصب، پروکسی سراسری
و اجرای خودکار را هم برمی‌گرداند و پیکربندی را نگه می‌دارد، مگر با گزینه
حذف کامل.
