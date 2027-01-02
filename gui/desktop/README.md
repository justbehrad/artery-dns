# The desktop app

<img src="screenshots/dashboard.webp" width="860" alt="The dashboard: connected, traffic of the last minute, the resolver in use, and the system proxy switched on">

`artery-gui` runs the Artery engine for you: import a profile, press Connect,
done. English and Persian. Windows, Linux and macOS.

*The pictures show a test network, with real traffic through a real tunnel.*

## Use it

Install it with one of the [packages](../../README.md#install), or put
`artery-gui` next to `artery` and start it.

1. **Add a profile.** Paste the `artery://` link that `artery share` printed, or
   the content of `client.json`, or drop the file on the window. Without any of
   these, *Set up a server* creates the configuration for a new server and lists
   the DNS records and commands it needs.
2. **Connect.** If that does not work within twelve seconds, the app tests the
   resolvers and says what is wrong: a wrong key, missing DNS records, a server
   that is down, or resolvers that are blocked.
3. **Use the tunnel.** Switch on *System proxy* for the browsers, or set the
   SOCKS5 or HTTP address in the program that should use it.

| Page | What it is for |
|---|---|
| Dashboard | state, traffic, the resolver in use, the addresses to use |
| Resolvers | how each one does, test them, find more, choose the strategy |
| Rules | which sites and networks go through the tunnel and which do not |
| Activity | what the engine reports, and the connection test |
| Settings | profiles, share links, language, start with the computer |

Closing the window does not end the tunnel. On Windows the icon next to the
clock brings the window back; elsewhere, start Artery again. *Quit Artery* in the
settings ends everything.

<img src="screenshots/resolvers.webp" width="430" alt="The resolvers page with four working resolvers"> <img src="screenshots/rules.webp" width="430" alt="The rules page with three rules">

## Good to know

- The window is a page that this program serves on `127.0.0.1`, shown by Edge,
  Chrome, Chromium, Brave or Vivaldi in a window of its own, with a browser
  profile of its own. Without one of them it opens in a tab of the default
  browser.
- The system proxy is set once the tunnel works. The settings that were there
  before are saved first and come back on disconnect, on exit, and after a crash
  with the next start. Works on Windows, macOS, GNOME and KDE.
- While the system proxy is on and the tunnel is down, browsers have no
  connection. That is deliberate: nothing goes out unprotected.
- The engine ends with the app, also when the app is killed (Windows and Linux).
  If the engine dies, it is started again.
- The local proxy has no password, so every program on the computer can use it.

## Command line

```
artery-gui [--background] [--port N] [--data-dir DIR] [--no-open]
```

`--background` starts without a window, `--no-open` prints the address of the
page instead of opening it. Profiles and settings are in
`%LOCALAPPDATA%\artery-gui` (Windows), `~/Library/Application Support/artery-gui`
(macOS) or `~/.local/share/artery-gui` (Linux).

## Security

Every user and every web page on the computer can reach `127.0.0.1`, so the
address alone is worth nothing:

- The window gets in with a code that works once and is never sent in a request
  line. It is exchanged for a token that every request needs.
- The `Host` header has to be exact, and requests that change something have to
  be JSON, from our own page, with a header foreign pages cannot send.
- Keys are stored in files only you can read. The page never gets to see a key;
  only the share link that you ask for contains it. Log lines are searched for
  the key before they are shown.
- The engine is the file next to the app, never one found through `PATH`.

## For developers

Rust without dependencies, 1.75 or newer. The page is plain HTML, CSS and
JavaScript in [`ui/`](ui) and is compiled in. `src/main.rs` lists the modules. The
app knows the tunnel only through [`status.json`](../STATUS-CONTRACT.md), the log
and the exit code of the engine.

```sh
cargo test
cargo build --release
python3 ../../tests/e2e/gui.py      # a real tunnel, the system proxy, the page
```

`ARTERY_ENGINE` points at another engine, `ARTERY_GUI_TAB=1` uses a browser tab.

MasterDnsVPN can be used as a second engine if its client is next to the app; see
[EXTERNAL-ENGINES.md](../../docs/EXTERNAL-ENGINES.md).

The font for Persian is [Vazirmatn](https://github.com/rastikerdar/vazirmatn)
(SIL Open Font License, [`ui/vazirmatn-OFL.txt`](ui/vazirmatn-OFL.txt)).

## فارسی

<img src="screenshots/dashboard-fa.webp" width="860" alt="داشبورد آرتری: تونل وصل است">

۱. **پروفایل اضافه کنید:** لینک `artery://` یا محتوای `client.json` را بچسبانید،
یا فایل را روی پنجره بیندازید. اگر هنوز سرور ندارید، «راه‌اندازی سرور» پیکربندی
را می‌سازد و رکوردهای DNS و دستورهای لازم را نشان می‌دهد.

۲. **اتصال را بزنید.** اگر تا دوازده ثانیه وصل نشود، برنامه رزولورها را می‌آزماید
و علت را می‌گوید: کلید اشتباه، نبودن رکورد DNS، خاموش بودن سرور یا مسدود بودن
رزولورها.

۳. **از تونل استفاده کنید:** «پراکسی سیستم» را برای مرورگرها روشن کنید، یا آدرس
SOCKS5 یا HTTP را در برنامهٔ موردنظر وارد کنید.

بستن پنجره تونل را قطع نمی‌کند. برای بستن کامل، در تنظیمات «بستن کامل آرتری» را
بزنید.
