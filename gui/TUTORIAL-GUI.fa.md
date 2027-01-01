# آموزش GUI پروژه‌ی artery با زبان Blood — از صفر تا داشبورد زنده

> این آموزش دقیقاً همان مسیری است که برای ساختنِ [`gui/prototype`](prototype/)
> رفتیم؛ اسکرین‌شات‌های واقعی در [`gui/screenshots/`](screenshots/) هستند.
> نقشه‌ی راه کامل: [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md).

---

## ۱. زبان Blood چیست؟

[Blood](https://blood-lang.org) ([گیت‌هاب](https://github.com/anomalyco/blood))
یک زبان برنامه‌نویسی سیستمی جدید از تیم Anomaly (سازنده‌ی OpenCode) است:

- به **کد native و WebAssembly** کامپایل می‌شود؛ بدون GC با مالکیت خطی (linear ownership).
- **typed effects** دارد: هر تابعی که به فایل/شبکه/ساعت دست می‌زند باید آن را در امضایش (`needs { ... }`) اعلان کند — همین قابلیت باعث شد کل موتور artery قابل audit باشد.
- سرعت کامپایل و اجرا بالاست، و یک **UI toolkit داخلی** دارد:
  - `pkg/ui` — GUI دسکتاپ/وب با رندر GPU (Vulkan/wgpu؛ هنوز pre-alpha).
  - **`pkg/tui` — رابط کاربری ترمینالی** با ویجت کامل (تب، جدول، دکمه، اسکرول) بدون هیچ وابستگی C/GPU — **همان چیزی که پروتوتایپ ما با آن ساخته شد** و روی Windows Terminal و Termux اندروید هم اجرا می‌شود.

⚠️ صداقت: Blood هنوز **pre-alpha** است (قبل از 1.0 سازگاری نسخه‌ها تضمین نمی‌شود). کل ریپازیتوری artery با نسخه‌ی پین‌شده‌ی `0.0.30` کار می‌کند (در CI هم همین است).

## ۲. نصب ابزار

### لینوکس / مک (و WSL)
```sh
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"
sudo apt install clang lld        # کلنگ ۱۶+ لازم است (Debian/Ubuntu)
blood --version                   # باید 0.0.30 یا سازگار بگوید
```

### ویندوز
```powershell
# نصب‌کننده‌ی رسمی (همانی که CI پروژه استفاده می‌کند):
curl -fsSL https://raw.githubusercontent.com/anomalyco/blood/HEAD/tools/install/install.ps1 -o install-blood.ps1
powershell -ExecutionPolicy Bypass -File install-blood.ps1
# سپس LLVM/Clang را نصب کنید (winget):
winget install LLVM.LLVM
# مسیرها را به PATH اضافه کنید: %LOCALAPPDATA%\Programs\Blood\bin و C:\Program Files\LLVM\bin
```

### اندروید (Termux)
```sh
pkg install clang git
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"
```
(برای build کل موتور artery روی Termux: `sh scripts/install-termux.sh`)

## ۳. اجرای داشبورد GUI پروتوتایپ

```sh
git clone https://github.com/justbehrad/artery-dns && cd artery-dns
cd gui/prototype          # پکیج مستقل — به موتور اصلی کاری ندارد
blood check               # ok
blood test                # 5/5 سبز
blood run                 # داشبورد تعاملی تمام‌صفحه!
```

کلیدها: `1..4` تب‌ها (داشبورد/رزولورها/قوانین/لاگ‌ها) · `↑↓` انتخاب ردیف ·
`r` اسکن مجدد · `p` توقف · `q` خروج.

حالت اسکرین‌شات (بدون ترمینال، خروجی ANSI خام یک فریم واقعی):
```sh
blood run -- --snapshot 0   # 0=داشبورد 1=رزولورها 2=قوانین 3=لاگ‌ها
```

![داشبورد](screenshots/tab0.png)
![رزولورها](screenshots/tab1.png)
![قوانین](screenshots/tab2.png)
![لاگ‌ها](screenshots/tab3.png)

## ۴. کد چطور کار می‌کند؟ (معماری Elm- مانند)

فایل `gui/prototype/main.blood` الگوی استاندارد `pkg/tui` را دنبال می‌کند:

```blood
// State: کل وضعیت UI در یک struct (Blood متغیر global ندارد)
pub struct State {
    pub tab: u64 = 0
    pub samples: Vec<u64> = Vec.new()   // حلقه‌ی ۱۲۰ ثانیه‌ای — همان شکل hud.blood
    pub resolvers: Vec<ResRow> = Vec.new()
    // ...
}

// draw: کل صفحه را از روی state می‌سازد (بدون side-effect)
fn draw(s: State, mut v: tui.View<Msg>) {
    v.col(tui.Box { width: .Fill, height: .Fill }) { mut v =>
        tui.kit.tabs(mut v, "tabs", items, s.tab)
        // ... پنل‌ها با tui.kit.panel / v.rich / v.text
    }
}

// update: رویدادها (دکمه/کیبورد) → تغییر state → رندر مجدد
fn update(mut s: State, msg: Msg) -> tui.Action { /* .Redraw / .Quit */ }

// main: سرویس‌های لازم را provide می‌کند و حلقه‌ی runtime را می‌چرخاند
pub fn main() -> u8 {
    provide { std.os.Libc, std.sys.Host, std.os.ExitCleanup, terminal.HostSys, terminal.TermWakeCtlSys } {
        let rt = tui.Runtime.new<Msg>(100, 32, ui.tokens.Theme.Dark, terminal.caps_from_env(), config)
        tui.run(mut rt, mut state, config, wake, inbox, draw, update, on_event)
    }
}
```

نکته‌های مهم:

- **داده‌ها فعلاً دمو هستند** ولی دقیقاً به شکل داده‌های واقعی موتور مدل‌سازی شده‌اند
  (حلقه‌ی throughput و رویدادها از `src/hud.blood`، جدول رزولورها از خروجی
  `artery scan`). اتصال به داده‌ی زنده = مایل‌استون GUI-1 در نقشه‌ی راه.
- **مانیفست پکیج** (`gui/prototype/package.blood`): وابستگی‌ها + **caps**
  (محدودیت دسترسی) + `allow_ffi` برای tui/terminal. Blood اجازه می‌دهد دسترسی
  هر وابستگی را صریح محدود کنید — همان فیلسوفی که audit موتور را ممکن کرد.
- **پکیج جدا است** تا هیچ‌وقت `blood check/test` پکیج اصلی را نشکند؛
  `blood-lint.json` آن همان allow-list ریشه را دارد.

## ۵. عیب‌یابی

| خطا | علت و حل |
|---|---|
| `could not start clang` | Clang 16+ نصب نیست یا در PATH نیست؛ در لینوکس `sudo apt install clang lld`؛ یا `BLOOD_CC=/path/to/clang-19` |
| `authority approval required (no files modified)` | Blood caps/grants می‌خواهد: خروجی `blood pkg add NAME --dry-run` دقیقاً می‌گوید چه `Dep`/`Grant`ی به `package.blood` اضافه شود؛ بعد `blood pkg lock` |
| `refused undeclared_dep: belongs to package X` | وابستگی را صریح در `deps` اضافه کنید و `blood pkg lock` بزنید |
| `utf8_boundary` trap حین کار با متن کاربر | روی `str` برش بایتی وسط کاراکتر چندبایتی نزنید؛ از `terminal.sanitize` استفاده کنید (قاعده‌ی پروژه) |
| تست‌ها در CI/محیط بدون clang | `blood test --engine vm` |

## ۶. قدم بعدی

1. **GUI-0**: قرارداد `status.json` → بعد پروتوتایپ به داده‌ی زنده وصل می‌شود (نه دمو).
2. **GUI-1**: تبدیل پروتوتایپ به ساب‌کامند `artery hud`.
3. مسیر ویندوز/اندروید: [`ROADMAP-GUI.fa.md`](ROADMAP-GUI.fa.md).

---

## English quick reference

```sh
# toolchain: https://blood-lang.org/install.sh  (+ Clang 16+ on PATH)
cd gui/prototype
blood check && blood test && blood run     # interactive TUI dashboard
blood run -- --snapshot 0..3               # headless ANSI frame (screenshots)
```

Stack: **Blood 0.0.30 + pkg/tui** (Elm-style `draw`/`update`, kits: tabs,
panel, status_bar, key_hints; theme `ui.tokens.Theme.Dark`). The prototype is
a separate package — the engine's `blood check/test/lint` are unaffected.
Next: GUI-0 status contract → GUI-1 live `artery hud` subcommand → Windows
tray (Tauri) and Android wrapper (VPNService+tun2socks). See
[ROADMAP-GUI.md](ROADMAP-GUI.md).

Sources about the language: [blood-lang.org](https://blood-lang.org) ·
[anomalyco/blood](https://github.com/anomalyco/blood) ·
[The New Stack on Blood's web framework](https://thenewstack.io/opencode-blood-web-framework) ·
[ClickHouse: "A database written in blood"](https://clickhouse.com/blog/a-database-written-in-blood)
