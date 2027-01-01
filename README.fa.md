<div align="center">

# آرتری (Artery)

**تونل DNS پایدار و چند-ریزالور — ترافیک شما را داخل کوئری‌های معمولی DNS
حمل می‌کند، وقتی تقریباً هیچ راه دیگری باز نیست.**

[![ci](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml/badge.svg)](https://github.com/justbehrad/artery-dns/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/justbehrad/artery-dns)](https://github.com/justbehrad/artery-dns/releases)
[![license](https://img.shields.io/github/license/justbehrad/artery-dns)](LICENSE)
![language](https://img.shields.io/badge/language-Blood%200.0.30-8b5cf6)

[English](README.md) · **فارسی**

```
اپ‌ها ──► پراکسی SOCKS5 / HTTP ──► کلاینت artery ──► رزولورهای بازگشتی ──► NS اصلی ──► اینترنت
                                        │        (UDP + TCP، چندمسیره)        (VPS شما)
                                        └── failover / roundrobin / mirror / aggregate ──┘
```

*ساخته‌شده برای بدترین شبکه‌ها: قطعی ملی، لیست‌سفید رزولورها، بازرسی عمیق
بسته‌ها — لحظه‌هایی که تنها بسته‌هایی که از دستگاه شما بیرون می‌روند کوئری‌های
DNS هستند و حتی آن‌ها هم فقط به چند رزولور محدود می‌رسند.*

</div>

---

## اسکرین‌شات‌ها

داشبورد تحویل‌شده — یک GUI ترمینالی تمام‌صفحه با `pkg/tui` خودِ زبان Blood
(در Windows Terminal / tmux / Termux تعاملی است؛ حالت `--snapshot` همین فریم‌ها
را بدون ترمینال رندر می‌کند):

| داشبورد | رزولورها |
|---|---|
| ![داشبورد](gui/screenshots/tab0.png) | ![رزولورها](gui/screenshots/tab1.png) |
| **قوانین** | **لاگ‌ها** |
| ![قوانین](gui/screenshots/tab2.png) | ![لاگ‌ها](gui/screenshots/tab3.png) |

## چرا آرتری وجود دارد

وقتی قطعی رخ می‌دهد، اول TLS می‌میرد، بعد QUIC و بعد VPNها — اما DNS بازگشتی
به‌کارش ادامه می‌دهد چون شبکه بدون آن از کار می‌افتد. آرتری دقیقاً از همان
شاهرگِ زنده عبور می‌کند: روی دستگاه شما لیستنر SOCKS5 و HTTP-CONNECT باز
می‌کند و ترافیکشان را کوئری‌به‌کوئری از راه رزولورهای بازگشتی به یک
nameserver اصلی که خودتان روی VPS کنترل می‌کنید می‌رساند — و از آنجا به
اینترنت واقعی.

به [زبان Blood](https://blood-lang.org) نوشته شده — زبان سیستمی جدید با
typed effects و مالکیت خطی: یک باینری استاتیک کوچک، بدون وابستگی runtime،
AES با شتاب سخت‌افزاری، و کامپایلری که effects و مالکیت را *اثبات* می‌کند —
دلیلی که پروژه‌ای با این رو‌به‌روییِ شبکه‌ی متخاصم، خط‌به‌خط قابل audit است.

> **انتظارات صادقانه.** همهٔ تونل‌های DNS کندند — در دنیای واقعی چند کیلوبایت
> تا چند ده کیلوبایت بر ثانیه به‌ازای هر رزولور، بسته به محدودیت‌های rate
> رزولور. آرتری برای پیام‌رسان، DNS و مرور سبک وقتی همه‌چیز مرده است —
> **نه برای ویدیو**. حملات *در-دسترس-نبودن* را خنثی می‌کند؛ ناشناسی نیست
> (بخش [امنیت](docs/SECURITY.md)).

## امکانات

| حوزه | چه چیزی می‌گیرید |
|---|---|
| **ترنسپورت‌ها** | UDP/53 با فال‌بک خودکار TCP/53 per-resolver، تطبیق TC، **DoH** (RFC 8484) و **DoT** (RFC 7858) روی TLS با AWS-LC، **SNI فریبندهٔ** opt-in (`tls_sni_override`)، پدینگ EDNS0، پدینگ توان-دو، فشرده‌سازی deflate |
| **پایداری** | بازچینی per-stream، ACK انتخابی (base + ماسک ۶۴ بیتی)، کنترل ازدحام AIMD، retransmit سریع، re-HELLO نگهبان با requeue، re-HELLO ضمنی بعد از ری‌استارت سرور، dialهای غیرمسدود سمت سرور |
| **استخر رزولور** | استراتژی‌های `failover` / `roundrobin` / `mirror` / `aggregate`، امتیاز سلامت و throughput هر رزولور، **بانک ۷۵۴تایی رزولورهای ایران** (پریست‌های `blackout`/`whitelist`/`public`)، `scan` راستی‌آزمایی‌شدهٔ end-to-end با بودجهٔ MTU هر رزولور |
| **سطح محصول** | SOCKS5 (با auth اختیاری) + HTTP CONNECT + PAC تولیدی + فروان‌دهندهٔ DNS تونلی، split tunneling (`rules_file`)، لینک‌های اشتراک `artery://`، ویزارد `setup`، `share`/`import`/`check`/`update`، CLI ان/**فا** (`--lang fa`)، داشبورد TUI تمام‌صفحه |
| **اعتماد** | AES-256-GCM + KDF با BLAKE2b به‌ازای هر جهت هر سشن، AEAD مقید به cid+seq، واترمارک ضد-replay + تازگی HELLO، چند-PSK با key id مشتق، rate limit per-source، فیلترهای خروجی allow/deny، وکتورهای interop بایت‌به‌بایت |

تازه‌های موج فعلی (PR #1): e2e زنده در CI، کورپوس fuzz پارسرها (۲۲۰۰+ ورودی
متخاصم در هر اجرا، هیچ‌کدام نباید trap کند)، وکتورهای wire گسترش‌یافته،
خانوادهٔ SNI override، رسپی endpoint پشت CDN (`examples/cdn/worker.js`) و
dialهای بالادستی غیرمسدود سمت سرور. فهرست کامل: [CHANGELOG.md](CHANGELOG.md).

## نصب

| پلتفرم | روش |
|---|---|
| لینوکس / مک / ویندوز (x86_64) | باینری + `SHA256SUMS` از [Releases](https://github.com/justbehrad/artery-dns/releases) |
| اندروید (Termux) | داخل Termux (نسخهٔ F-Droid): `sh scripts/install-termux.sh` |
| سرور VPS | `sudo sh scripts/install-server.sh` (بررسی checksum با fail-closed، idempotent، `--unattended`/`--dry-run`) یا `docker compose up -d` |
| از سورس | شروع سریع پایین (ابزار Blood + Clang 16+ لازم است) |

رسپی‌های دامنه/VPS/مانیتورینگ رایگان: [docs/FREE-INFRA.md](docs/FREE-INFRA.md).

## شروع سریع

### ۰ · Build

```sh
curl -fsSL https://blood-lang.org/install.sh | sh
export PATH="$HOME/.blood/bin:$PATH"
git clone https://github.com/justbehrad/artery-dns && cd artery-dns
blood check && blood test          # کل تست‌ها باید سبز شود
blood build -o artery
```

### ۱ · یک کلید مشترک

```sh
./artery keygen
# psk: TG+eElxbE17DQVuM1+eHxxoQQW11jKKY80X7s3IRYa0
```

### ۲ · سرور (VPS با زیردامنهٔ delegate‌شده)

یک رکورد `A` به سرور و یک رکورد `NS` که `t.yourdomain.com` را به آن delegate
کند، بعد:

```sh
sudo ./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53
```

راهنمای کامل (چند-PSK، systemd، endpoint پشت CDN، داکر):
[docs/DEPLOY.fa.md](docs/DEPLOY.fa.md).

### ۳ · کلاینت

```sh
./artery client \
  --domain t.yourdomain.com --psk <PSK> \
  --resolvers 1.1.1.1,8.8.8.8,9.9.9.9,tcp://9.9.9.9:53 \
  --socks 127.0.0.1:1080 --hud
```

کلاینت همه‌چیز را موقع استارت اعتبارسنجی می‌کند — اگر `query_payload` در
بودجهٔ QNAME دامنهٔ شما جا نشود، به‌جای یک تونل مرده، دقیقاً **حداکثر مجاز**
را می‌گوید.

### ۴ · قبل از اعتماد به یک لیست، اسکن بگیرید

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000 --save resolvers.json
```

```
resolver                     rtt   rcode  tunnel  max_query
1.1.1.1:53                    42    3      yes     117
8.8.8.8:53                    38    3      yes     117
```

`tunnel=yes` یعنی مسیر تونل رمز از طریق آن رزولور به‌صورت end-to-end
راستی‌آزمایی شده (تازگی با echo مُهر زمان — ضد-replay). `--save` بذر سلامت
استخر می‌شود (`history_file`).

### ۵ · استفاده

```sh
curl --socks5-hostname 127.0.0.1:1080 https://example.com
```

پروکسی مرورگر/سیستم را روی `socks5://127.0.0.1:1080` بگذارید (یا پراکسی HTTP
+ `/pac` اگر `http_listen` روشن است). داشبورد TUI با `blood run` داخل
[`gui/prototype`](gui/) باز می‌شود — یا `--hud` برای خط وضعیت تک‌خطی در
اسکریپت‌ها.

### اندروید (Termux)

```sh
sh scripts/install-termux.sh
cd ~/artery-dns && ./artery client --config client.json --hud
```

با هر اپ VPN دارای SOCKS جفت کنید؛ باتری Termux را **Unrestricted** کنید و از
`termux-wake-lock` استفاده کنید.

### اشتراک کانفیگ با یک دوست — `artery://`

```sh
./artery share --config client.json          # artery://<base64url(json)>
./artery share --config client.json --qr     # + دستورالعمل رندرِ «آفلاین»
./artery import --link "artery://…" --out client.json
```

لینک کل بوت‌استرپ است — `domain`، `psk`، `resolvers`، `mode` و اختیاری‌های
`note` و `tls_sni_override` — یعنی JSON کوچکی که base64url شده تا در اپ‌های
چت دست‌نخورده بماند.

> ⚠️ **هرگز** لینک `artery://` را در مولد QR وب یا هر وب‌سایتی وارد نکنید —
> لینک شامل PSK شماست. `--qr` راه امن را چاپ می‌کند: `qrencode -t ANSIUTF8`
> به‌صورت محلی. آرتری عمداً کدگذار QR ندارد.

## رابط کاربری (GUI)

داشبورد بالا یک پکیج جدا از Blood است ([`gui/prototype`](gui/prototype/)) —
بدون هیچ اثری روی موتور. برنامهٔ کامل پلتفرم‌ها (قرارداد وضعیت → ساب‌کامند
`artery hud` → تری ویندوز با Tauri → APK اندروید با VPNService + tun2socks و
پایلوت `pkg/ui`) و سند کامل تحویل کار در مسیر GUI:

| سند | چیست |
|---|---|
| [`gui/SPEC-GUI.md`](gui/SPEC-GUI.md) | **سند تحویل** — قراردادهای داده (`artery://`، `status.json`)، همهٔ صفحه‌ها، معیار پذیرش |
| [`gui/ROADMAP-GUI.fa.md`](gui/ROADMAP-GUI.fa.md) · [English](gui/ROADMAP-GUI.md) | مایل‌استون‌های GUI-0…GUI-8 برای ویندوز و اندروید |
| [`gui/TUTORIAL-GUI.fa.md`](gui/TUTORIAL-GUI.fa.md) | آموزش فارسی: نصب، build، اجرا، معماری |

## تنظیمات

همه‌چیز JSON + override های CLI است؛ فایل‌های نمونه با توضیح در
[`examples/`](examples/). پرکاربردترین کلیدها:

| کلید | پیش‌فرض | معنی |
|---|---|---|
| `socks_listen` / `http_listen` | `127.0.0.1:1080` / خاموش | پراکسی‌های محلی (HTTP همچنین `/pac` را سرو می‌کند) |
| `domain` / `psk` / `psks` | – | زیردامنهٔ تونل + کلید(های) مشترک |
| `resolvers` | – | ورودی‌های `ip`، `ip:port`، `udp://`، `tcp://`، `tls://`، `https://` |
| `mode` | `failover` | `failover` / `roundrobin` / `mirror` / `aggregate` |
| `query_payload` / `down_payload` | `110` / `1100` | بودجهٔ هر کوئری (اعتبارسنجی دقیق) |
| `rules_file` | خالی | قوانین split-tunnel (DOMAIN-SUFFIX / IP-CIDR → direct\|tunnel) |
| `dns_listen` / `dns_forward` | خاموش / `1.1.1.1:53` | DNS محلی از طریق تونل |
| `pacing` / `pad_pow2` / `edns_pad` | روشن / روشن / خاموش | شکل‌دهی مخفی‌کاری |
| `dial_timeout_ms` | `4000` | مهلت dial غیرمسدود (سرور) |
| `tls_sni_override` | خالی | SNI فریبنده برای رزولورهای `tls://`/`https://` (opt-in) |
| `max_qps_per_src` | `20` | توکن‌باکت per-source (سرور) |
| `lang` | `en` | زبان پیام‌ها: `en` / `fa` |

تنظیمات کامل با توضیح: [`examples/client.json`](examples/client.json) ·
قالب wire: [docs/PROTOCOL.md](docs/PROTOCOL.md).

## چطور زنده می‌ماند

- **مرگ یک رزولور تونل را نمی‌کشد** — ردیابی per-resolver، re-HELLO نگهبان با
  requeue، و استخر هیچ‌وقت به «ارسال به هیچ‌جا» منحل نمی‌شود.
- **ری‌استارت سرور خودش را ترمیم می‌کند** — دیتاگرام سشن-ناشناخته سشن را
  بازسازی و HELLO_ACK را در یک رفت‌وبرگشت جواب می‌دهد.
- **محدودیت‌های rate رعایت می‌شوند، نه جنگیدن با آن‌ها** — پنجرهٔ AIMD،
  backoff پول، توکن‌باکت‌ها؛ `roundrobin`/`aggregate` بار را پخش می‌کنند.
- **TC یک سیگنال است، نه یک ازدست‌رفتن** — جواب TC رزولور را استریک و hint
  downlink را نصف می‌کند به‌جای گیرکردن.
- **Replay محدود است؛ جواب جعلی روی تگ AEAD می‌میرد** — رزولور ربوده‌شده
  NXDOMAIN می‌گیرد، هرگز crash نه.

یادداشت‌های طراحی: [docs/PROTOCOL.md](docs/PROTOCOL.md) · مقایسه با ابزارهای
الهام‌بخش: [docs/COMPARISON.md](docs/COMPARISON.md) · رفع رایج‌ترین خرابی‌ها:
[docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## چیدمان مخزن

```
main.blood            CLI: keygen / server / client / scan / check / share / import / setup / update
src/                  موتور: wire، cryptoutil، sess (ARQ)، balancer، ترنسپورت‌ها، پراکسی‌ها، scan، config، i18n، hud، dialq
gui/                  مسیر GUI: سند ساخت، نقشهٔ راه (en+fa)، پروتوتایپ داشبورد pkg/tui، اسکرین‌شات‌ها، آموزش
audit/                گذرهای مستقل audit (یافته‌های N گذر دوم)
docs/                 deploy، protocol، security، troubleshooting، برنامهٔ پلتفرم‌ها، راهنماهای فارسی
tests/e2e/            هارنس end-to-end با پایپ‌لاین واقعی (در CI اجرا می‌شود)
scripts/              install-server.sh، install-termux.sh، doh_smoke.blood
examples/             کانفیگ‌های نمونه + رسپی CDN worker
```

## نقشهٔ مستندات

| سند | کاربرد |
|---|---|
| [docs/DEPLOY.fa.md](docs/DEPLOY.fa.md) · [English](docs/DEPLOY.md) | راهنمای سرور + کلاینت |
| [docs/GUIDE-FA.md](docs/GUIDE-FA.md) | راهنمای گام‌به‌گام فارسی برای کاربر عادی |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | قالب wire + وکتورهای interop |
| [docs/HYBRID-TRANSPORTS.md](docs/HYBRID-TRANSPORTS.md) | خانوادهٔ SNI، CDN fronting، چک‌لیست پذیرش |
| [docs/DOH.md](docs/DOH.md) | اثرانگشت DoH/DoT، محدودیت‌های صادقانه |
| [docs/SECURITY.md](docs/SECURITY.md) | مدل تهدید، مدیریت اسرار |
| [docs/PLAN-WINDOWS.md](docs/PLAN-WINDOWS.md) / [docs/PLAN-ANDROID.md](docs/PLAN-ANDROID.md) | پکیج‌های کار پلتفرم‌ها |
| [docs/ROADMAP.md](docs/ROADMAP.md) | نقشهٔ راه موتور (trackهای C/D/E) |
| [docs/AUDIT.md](docs/AUDIT.md) + [audit/](audit/) | auditها (رفع‌شدهٔ A-xx، بازِ O-xx، گذر دوم N-xx) |
| [CHANGELOG.md](CHANGELOG.md) | یادداشت‌های انتشار |
| [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) | حلقهٔ ابزار، سیاست lint، چک‌لیست PR |

## Auditها

آرتری به‌صورت گذرِ گذر audit می‌شود و هر فیکس با تست رگرسیون می‌آید:

- [`docs/AUDIT.md`](docs/AUDIT.md) — گذر اول (v2.1.0): رفع‌شده‌های A-01…A-13 و
  بازِ O-01…O-13.
- [`audit/AUDIT-SECOND-PASS-2027-01-02.md`](audit/AUDIT-SECOND-PASS-2027-01-02.md)
  — گذر دوم مستقل: چهار مورد O را دوباره تأیید و ۲۵ یافتهٔ جدید (N-01…N-25) با
  ترتیب پیشنهادی رفع اضافه کرد. O-01/O-07/O-08 همان‌موج رفع شدند (PR #1)؛ قبل
  از فیکس هر N-item، هم‌پوشانی را چک کنید.
- استک رمز (std.crypto با AES-256-GCM + BLAKE2b و TLS با AWS-LC) کیفیتی در
  حد کتابخانه دارد اما **unaudited** است — [docs/SECURITY.md](docs/SECURITY.md).

## مشارکت

[docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) و [`AGENTS.md`](AGENTS.md) را
بخوانید: در هر PR «`blood check && blood lint && blood test --engine vm`»
سبز، یک تست رگرسیون برای هر فیکس، تغییرات wire همیشه همراه PROTOCOL.md در
همان کامیت، و هشدارهای lint بلاکر ریلیز هستند. کار GUI از
[`gui/SPEC-GUI.md`](gui/SPEC-GUI.md) شروع می‌شود.

## مجوز

MIT — [LICENSE](LICENSE). مسئولانه و مطابق قوانین محلی خود استفاده کنید؛ این
ابزاری است برای رسیدن به اینترنتِ باز وقتی باز بودنش گرفته شده.
