<div align="center">

<img src="gui/pulse/artery.png" width="88" alt="Artery">

# Artery · شاهرگ

**تونل DNS پایدار و چند-ریزالور، نوشته‌شده با [زبان Blood](https://blood-lang.org).**

[![ci](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml/badge.svg)](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/justbehrad/artery-dns)](https://github.com/justbehrad/artery-dns/releases)
[![license](https://img.shields.io/github/license/justbehrad/artery-dns)](LICENSE)
![language](https://img.shields.io/badge/language-Blood%200.0.30-dc142b)

[English](README.md) · **فارسی**

آرتری ترافیک TCP برنامه‌هایی را که به پراکسی محلی SOCKS5 یا HTTP وصل کرده‌اید، از طریق DNS به سرور شما می‌رساند. اگر یکی از مسیرها قطع شود، کلاینت می‌تواند از رزولور دیگری استفاده کند.

[دریافت موتور](https://github.com/justbehrad/artery-dns/releases) · [اجرای پیش‌نمایش Blood](gui/pulse/) · [راهنمای راه‌اندازی](docs/DEPLOY.fa.md)

<img src="gui/pulse/dashboard.png" width="860" alt="پیش‌نمایش شاهرگ با قلب تپنده، نمودار ترافیک و انتخاب رزولور">

**پیش‌نمایش ویندوز** · وضعیت اتصال، ضربان قلب و نمودار ترافیک در این رابط نمایشی هستند. برای مشاهدهٔ اتصال واقعی، کلاینت را اجرا کنید و داشبورد `artery hud` را باز کنید.

[نصب](#install) · [شروع سریع](#quick-start) · [رابط کاربری](#the-gui-artery-hud--شاهرگ-روی-صفحه) · [چطور کار می‌کند](#how-it-works) · [امنیت](#security--threat-model) · [build از سورس](#build-from-source) · [مرجع](#reference)

</div>

```
اپ SOCKS5/HTTP ──► کلاینت artery ──► رزولورهای بازگشتی ──► NS اختصاصی شما ──► اینترنت
                        │   (UDP+TCP+DoT+DoH، چند-مسیره)   (روی VPS)
                        └── failover / roundrobin / mirror / aggregate ──┘
```

## اسکرین‌شات‌ها

<table align="center">
<tr>
<td align="center"><img src="gui/screenshots/tab0.png" width="220" alt="داشبورد"><br><sub>داشبورد — بج وضعیت، نرخ زنده، اسپارک‌لاین</sub></td>
<td align="center"><img src="gui/screenshots/tab1.png" width="220" alt="سلامت رزولورها"><br><sub>سلامت رزولورها — RTT، rcode، پروب تونل، MTU</sub></td>
</tr>
<tr>
<td align="center"><img src="gui/screenshots/tab2.png" width="220" alt="قوانین"><br><sub>قوانین split-tunnel (نمای فقط-خواندنی)</sub></td>
<td align="center"><img src="gui/screenshots/tab3.png" width="220" alt="لاگ رویدادها"><br><sub>لاگ رویداد — failoverها، HELLOها، PSK ردکت‌شده</sub></td>
</tr>
</table>

داشبورد، TUI ساب‌کامند `artery hud` است — یک باینری، در Windows Terminal و
Termux و هر ترمینال دسکتاپی اجرا می‌شود. تم: **قرمز شاهرگی روی نزدیک-سیاه**
(شاهرگ = artery). تری native و اپ اندروید مایل‌استون‌های بعدی‌اند —
[gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md).

---

## چرا artery

- **از چیزهایی که VPN را می‌کشند جان سالم به در می‌برد.** نه یک رزولور — یک
  *استخر* روی UDP/53، TCP/53، پورت‌های غیرمعمول، DoT (853) و DoH (443).
  سلامت per-resolver، re-HELLO نگهبان، پروب تونل ضد-replay، کنترل ازدحامی که
  محدودیت‌های rate رزولور را رعایت می‌کند.
- **راستی‌آزمایی end-to-end، نه ادعا.** `artery scan` هر رزولور را *از داخل
  تونل رمز* با echo مُهر زمان پروب می‌کند (ضد-replay)، MTU واقعی هر کوئری را
  پیدا می‌کند و چیزی را رتبه می‌دهد که روی شبکهٔ شما واقعاً کار می‌کند.
- **دو بار audit شده، باز هم.** گذر اول (A-01…A-13) چهار باگ ship‌شده را که
  هارنس e2e واقعی پیدا کرده بود رفع کرد؛ گذر دوم مستقل (N-01…N-25) سرور و
  کلاینت را محکم‌تر کرد — یافته‌ها و فیکس‌ها عمومی‌اند در [`audit/`](audit/).
- **پروتکلی که می‌شود از نو پیاده‌سازی کرد.** قالب wire نسخهٔ v2 با وکتورهای
  interop بایت‌به‌بایت فریز شده (`src/wirevectors.blood`) — یک کلاینت مستقل
  می‌تواند framing و رمز را آفلاین و از روی [docs/PROTOCOL.md](docs/PROTOCOL.md)
  راستی‌آزمایی کند.
- **یک باینری استاتیک کوچک**، هیچ جز libc. کل موتور — رمز (AES-256-GCM +
  BLAKE2b)، ترنسپورت ARQ، پراکسی‌ها، اسکنر، TUI — با
  [Blood](https://blood-lang.org) است، زبان سیستمی جدید با typed effects.

> **انتظارات صادقانه.** همهٔ تونل‌های DNS کندند — چند کیلوبایت تا چند ده
> کیلوبایت بر ثانیه به‌ازای هر رزولور، بسته به rate limit خودش. آرتری برای
> پیام‌رسان، DNS و مرور سبک وقتی همه‌چیز مرده است — **نه برای ویدیو**.
> حملات *در-دسترس-نبودن* را خنثی می‌کند، نه تحلیل ترافیک را: اندازه و زمان‌بندی
> کوئری‌ها قابل‌مشاهده است؛ `pad_pow2`، pacing و پدینگ EDNS0 آن سطح را کوچک
> می‌کنند، پاک نمی‌کنند.

---

## نصب

دانلودها: **[GitHub Releases](https://github.com/justbehrad/artery-dns/releases/latest)**
(باینری‌های linux / macOS / Windows + SHA256SUMS؛ هیچ باینری‌ای در این مخزن
کامیت نمی‌شود).

| پلتفرم | نکته‌ها |
|---|---|
| **ویندوز** (10/11) | فایل `.exe` امضانشده است → SmartScreen پیام *"Windows protected your PC"* می‌دهد — false positive شناخته‌شده برای ابزارهای DNS-tunneling، **بدافزار نیست**. **More info → Run anyway**؛ در صورت شک، SHA-256 صفحهٔ release را چک کنید. داشبورد: `scripts/install-hud.ps1` پروفایل TUI + شورتکات منوی استارت + autostart اختیاری را نصب می‌کند. |
| **لینوکس** | باینری استاتیک؛ مستقیم اجرا کنید. داشبورد: `./artery hud --config client.json`. |
| **مک** | باینری امضانشده → اولین اجرا: راست‌کلیک → **Open**، یا `xattr -d com.apple.quarantine ./artery`. |
| **اندروید** (Termux) | `sh scripts/install-termux.sh` (وابستگی‌ها + ابزار + build + تست‌ها)، بعد `./artery client --config client.json --hud`. با هر اپ VPN دارای SOCKS جفت کنید؛ راهنمای فارسی: [docs/GUIDE-FA.md](docs/GUIDE-FA.md). |

**نمی‌خواهید کانفیگ را دستی بنویسید؟** `./artery setup` چند سؤال می‌پرسد (یا
با `--yes` فلگ بگیرید)، `server.json` + `client.json` را می‌نویسد، رکوردهای
DNS، یونیت systemd و قدم‌های بعدی را چاپ می‌کند. همه‌چیز دوزبانه است:
`--lang fa` (یا `"lang": "fa"`).

**نقطهٔ شروع بدون-تنظیمات:** بانک رزولورهای ایران
(`examples/resolvers-ir.txt`، ۷۵۴ ورودی) و پریست‌های
`--preset blackout|whitelist|public` یک لیست رزولورِ کارا برایتان می‌سازند —
تنظیمات خودتان هرگز بازنویسی نمی‌شود
([docs/RESOLVERS-IR.md](docs/RESOLVERS-IR.md)).

---

## شروع سریع

### ۱. کلید مشترک را بسازید

```sh
./artery keygen
# psk: TG+eElxbE17DQVuM1+eHxxoQQW11jKKY80X7s3IRYa0
```

### ۲. سرور (یک VPS بیرون از شبکهٔ فیلترشده)

یک زیردامنه به سرورتان اشاره دهید — یک رکورد `A` و یک delegate رکورد `NS`:

| # | نوع | نام | مقدار | کاربرد |
|---|------|------|-------|---------|
| 1 | A  | `ns.yourdomain.com` | `203.0.113.10`  | اشارهٔ یک hostname به سرور شما |
| 2 | NS | `t.yourdomain.com`  | `ns.yourdomain.com` | delegate کردن زیردامنهٔ تونل |

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
# ترنسپورت دوم اختیاری:  --listen-tcp 0.0.0.0:5353
# سطح کنترل/ادمین اختیاری:  --admin-listen 127.0.0.1:9000 --control-token <16+ کاراکتر>
```

یا با فایل کانفیگ: `sudo ./artery server --config server.json`
([examples/server.json](examples/server.json)). نصب‌کنندهٔ idempotent با
بررسی checksum از جنس fail-closed: `scripts/install-server.sh` — راهنمای کامل
در [docs/DEPLOY.fa.md](docs/DEPLOY.fa.md) (چند-PSK، systemd، داکر، رسپی L3
پشت CDN در §8، رسپی‌های زیرساخت رایگان در
[docs/FREE-INFRA.md](docs/FREE-INFRA.md)).

### ۳. کلاینت

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53 \
  --socks 127.0.0.1:1080
```

کلاینت همه‌چیز را موقع استارت اعتبارسنجی می‌کند — اگر `query_payload` در
بودجهٔ QNAME دامنهٔ شما جا نشود، به‌جای یک تونل مرده دقیقاً **حداکثر مجاز**
را می‌گوید.

### ۴. قبل از اعتماد به یک لیست، اسکن بگیرید

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> --resolver-file resolvers.txt --timeout 2000
```

```
resolver                     rtt   rcode  tunnel  max_query
1.1.1.1:53                   42    3      yes     117
tls://9.9.9.9:853            55    0      yes     121
https://dns.quad9.net/dns-query  61  0    yes     121
```

`tunnel=yes` یعنی *مسیر تونل رمزشده* از طریق آن رزولور به‌صورت end-to-end
راستی‌آزمایی شده (echo مُهر زمان — ضد-replay). `--csv` برای اسکریپت‌ها؛
`--save resolvers.json` استخر و داشبورد را تغذیه می‌کند؛ `artery check`
همان پروب‌ها را به‌شکل self-test پاس/فیل اجرا می‌کند.

### ۵. استفاده

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

SOCKS5 (auth اختیاری) + پراکسی HTTP CONNECT با فایل PAC تولیدی؛ یک
فروان‌دهندهٔ DNS محلی (`dns_listen`) برای اپ‌هایی که تنظیمات پراکسی را نادیده
می‌گیرند؛ قوانین split-tunnel (`rules_file`) تا سایت‌های داخلی مستقیم بمانند.

### اشتراک کانفیگ با یک دوست

```sh
./artery share --config client.json      # چاپ artery://<base64url>
./artery share --config client.json --qr # لینک + مراحل رندر QR «آفلاین»
./artery import --link artery://... --out client.json
```

**هرگز** لینک `artery://` را در مولد QR وب یا هر وب‌سایتی وارد نکنید — لینک
شامل PSK شماست. `--qr` راه صادقانهٔ آفلاین را چاپ می‌کند (`qrencode`).
آرتری عمداً کدگذار QR ندارد: یک QR دست‌سازِ راستی‌آزمایی‌نشده می‌تواند در
قحطی اینترنت کانفیگ اسکن‌شده را بی‌سروصدا خراب کند.

---

## رابط کاربری (شاهرگ روی صفحه)

`./artery hud --config client.json` — داشبورد تمام‌صفحهٔ چهارتبه‌ای در
**قرمز شاهرگی روی نزدیک-سیاه**: بج وضعیت اتصال با ضربان، نرخ‌های زندهٔ
بالا/پایین و اسپارک‌لاین، سلامت رزولورها (زنده/استریک، cooldown)، قوانین
split-tunnel و حلقهٔ رویدادها — همه تغذیه‌شده از
[قرارداد وضعیت](gui/STATUS-CONTRACT.md) فریز‌شده که موتور روی
`status_json_path` می‌نویسد، با PSK که اثبات‌شده هرگز روی صفحه نیست (یک تست
فریم‌های رندرشده را grep می‌کند). کیبورد: `1-4` تبع‌ها، `↑↓` انتخاب،
`r` اسکن مجدد، `p` توقف، `q` خروج. `--hud` را برای خط وضعیت تک‌خطی در
اسکریپت‌ها/SSH نگه دارید.

پوسته‌های native در نقشهٔ راه: تری ویندوز (Tauri 2)، اپ اندروید
(VPNService + Compose) و پایلوت `pkg/ui` خونِ Blood — همه کلاینت‌های نازکِ
همان موتور. قرارداد کامل طراحی + ساخت در
[gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md) است؛ اگر هر GUI مرد، موتور headless
به کارش ادامه می‌دهد.

## چطور کار می‌کند

داخل DNS. کلاینت هر payload را با AES-256-GCM زیر کلیدی مشتق‌شده از PSK مُهر
می‌کند (AAD مقید به cid+seq، KDF با BLAKE2b، مقید به نسخه)، آن را داخل کوئری‌های
معمولی DNS می‌پیچد (جواب‌های TXT به‌عنوان downlink برمی‌گردند) و یک لایهٔ ARQ —
ACK انتخابی، کنترل ازدحام AIMD، retransmit سریع — کانالِ پُر‌اتلاف و
محدودیت‌دار را شبیه یک stream رفتار می‌دهد. سرور شبیه یک nameserver اصلیِ
آرام است که جواب TXT می‌دهد؛ هر چیزی که دیتاگرام تونل معتبر نباشد NXDOMAIN
می‌گیرد. پروتکل، بایت‌های wire و وکتورهای interop که آن‌ها را فریز می‌کنند:
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## امنیت و مدل تهدید

- **بدون تلمتری، همیشه.** تنها فراخوان شبکهٔ غیر-DNS، چک report-onlyِ
  `update` است.
- **رمز، std.crypto خود Blood است (AES-256-GCM + BLAKE2b) — در سطح
  یکپارچه‌سازی unaudited**؛ TLS هم AWS-LC است (کتابخانهٔ audited، فقط wrapper).
  برای «دسترسی» استفاده کنید نه «ناشناسی» — VPS شما ترافیک‌تان را می‌بیند و
  متادیتای DNS-tunnel (اندازه، زمان‌بندی) قابل‌مشاهده است.
- **Replay محدود است** (HELLO مُهرزمان + واترمارک LRU + AAD مقید به seq)؛
  **جواب‌های جعلی روی تگ می‌میرند** و NXDOMAIN می‌گیرند.
- **یافته‌ها عمومی‌اند.** گذر اول: [docs/AUDIT.md](docs/AUDIT.md)
  (A-01…A-13، رفع‌شده). گذر دوم:
  [audit/AUDIT-SECOND-PASS-2027-01-02.md](audit/AUDIT-SECOND-PASS-2027-01-02.md)
  (N-01…N-25 — موارد High سمت سرور N-01…N-05/N-07 رفع شده‌اند؛ موارد سمت
  کلاینت با ترتیب پیشنهادی رفع داخل همان سند است).
- مدل کامل + محدودیت‌های صادقانه: [docs/SECURITY.md](docs/SECURITY.md).

## build از سورس

```sh
curl -fsSL https://blood-lang.org/install.sh | sh   # Blood 0.0.30، پین‌شده
export PATH="$HOME/.blood/bin:$PATH"
git clone https://github.com/justbehrad/artery-dns && cd artery-dns
blood check && blood lint && blood test              # گِیت؛ در CI هم هست
blood build -o artery
bash tests/e2e/e2e.sh ./artery                       # پایپ‌لاین واقعی، ۸ چک
```

برای build native به Clang 16+ نیاز است (`apt install clang lld`). باینری‌های
ریلیز + SHA256SUMS به GitHub Releases پیوست می‌شوند؛ CI آن‌ها را
بازتولیدپذیر می‌سازد (ابزار پین‌شده، `package.lock` کامیت‌شده،
`SOURCE_DATE_EPOCH`).

## مرجع

| سند | چه چیزی داخلش است |
|---|---|
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | قالب wire، رمز، وکتورهای interop |
| [docs/DEPLOY.fa.md](docs/DEPLOY.fa.md) / [DEPLOY.md](docs/DEPLOY.md) | عملیات سرور، رکوردهای DNS، L3 پشت CDN، ران‌بوک چرخش کلید |
| [docs/GUIDE-FA.md](docs/GUIDE-FA.md) | راهنمای گام‌به‌گام فارسی برای کاربر عادی |
| [docs/AGENT-RUNBOOK.fa.md](docs/AGENT-RUNBOOK.fa.md) | راهنمای اجرای کامل برای ایجنت/اپراتور: سرور، DNS، کلاینت، عیب‌یابی |
| [docs/ADMIN.md](docs/ADMIN.md) | پروتکل کنترل loopback (`stats`، عملیات PSK) |
| [gui/BUILD-GUIDE.md](gui/BUILD-GUIDE.md) | قرارداد کامل ساخت GUI برای مشارکت‌کنندهٔ بعدی |
| [gui/ROADMAP-GUI.fa.md](gui/ROADMAP-GUI.fa.md) · [English](gui/ROADMAP-GUI.md) | مایل‌استون‌های GUI-0…GUI-8 |
| [gui/STATUS-CONTRACT.md](gui/STATUS-CONTRACT.md) | اسکیمای فریز‌شدهٔ status.json v1 |
| [gui/TUTORIAL-GUI.fa.md](gui/TUTORIAL-GUI.fa.md) | آموزش فارسی GUI: نصب، build، اجرا، معماری |
| [docs/HYBRID-TRANSPORTS.md](docs/HYBRID-TRANSPORTS.md) | پلی‌بوک ضد-فیلترینگ: خانوادهٔ SNI، نردبان degrade، CDN fronting |
| [docs/DOH.md](docs/DOH.md) | ترنسپورت‌های DoH/DoT + محدودیت‌های اثرانگشت صادقانه |
| [docs/RESOLVERS-IR.md](docs/RESOLVERS-IR.md) | بانک رزولورهای ایران + پریست‌ها |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | رایج‌ترین حالت‌های خرابی |
| [docs/COMPARISON.md](docs/COMPARISON.md) | در برابر ابزارهای الهام‌بخش |
| [docs/SECURITY.md](docs/SECURITY.md) | مدل تهدید، گزارش‌دهی |
| [audit/](audit/) | هر دو گذر audit، عمومی |

## سپاس‌ها

روی شانه‌های جامعهٔ DNS-tunnel ساخته شده — DNSTT، thefeed و سال‌ها مهندسی
قحطی اینترنت. تفاوت‌های صادقانه را در
[docs/COMPARISON.md](docs/COMPARISON.md) بخوانید.

## مجوز

MIT — [LICENSE](LICENSE). مسئولانه و مطابق قوانین محلی خود استفاده کنید؛ این
ابزاری است برای رسیدن به اینترنتِ باز وقتی باز بودنش گرفته شده.
