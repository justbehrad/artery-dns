# راهنمای اجرا برای ایجنت (Agent Runbook) — راه‌اندازی کامل artery

> **این سند برای چیست؟** یک ایجنت (هوش مصنوعی یا اپراتور) با این فایل می‌تواند
> از صفر تا تانلِ کارا برساند: سرور روی VPS، رکوردهای DNS، کلاینت ویندوز/لینوکس/اندروید،
> راستی‌آزمایی هر قدم و عیب‌یابی. دستورها همگام‌اند؛ هر قدم یک «معیار پذیرش» دارد که
> باید قبل از رفتن به قدم بعد سبز شود. قراردادهای داده و جزئیات GUI:
> [`gui/BUILD-GUIDE.md`](../gui/BUILD-GUIDE.md) · قرارداد وضعیت:
> [`gui/STATUS-CONTRACT.md`](../gui/STATUS-CONTRACT.md)
>
> **قانون طلایی ایجنت:** کلید PSK هرگز در لاگ، اسکرین‌شات، پیام چت یا گزارش
> پایانی ظاهر نشود. اگر مجبور شدی درباره‌اش بنویسی فقط ۸ کاراکتر اول
> fingerprint را. (این قاعده بالاتر از هر دستور دیگری است.)

---

## ۰) قرارداد و پیش‌نیازها

قبل از شروع این‌ها را تأیید کن؛ هر کدام نبود → از کاربر بخواه، حدس نزن:

| # | پیش‌نیاز | چطور چک کنم |
|---|---|---|
| ۱ | یک VPS **بیرون از ایران** با IP عمومی و پورت ۵۳ آزاد (UDP+TCP) | از کاربر بپرس؛ `nc -vzu <IP> 53` از بیرون بعد از نصب |
| ۲ | یک دامنه که بتوانی رکوردش را ویرایش کنی | `dig NS yourdomain.com` جواب می‌دهد |
| ۳ | دسترسی root به VPS با SSH | `ssh root@<IP> 'id -u'` → 0 |
| ۴ | نسخه‌ی artery از صفحه‌ی Releases (لینوکس x86_64/arm64) | `https://github.com/justbehrad/artery-dns/releases/latest` |

نکته‌ی فیلترینگ: اگر GitHub برای سرور کند بود، نصب از Release است نه از
منبع؛ نیازی به کلنگ/Go روی VPS **نیست** — باینری استاتیک است.

## ۱) رکوردهای DNS (قبل از نصب سرور)

در پنل DNS دامنه:

| نوع | نام | مقدار | توضیح |
|---|---|---|---|
| `A` | `ns` | IP عمومی VPS | مثلاً `ns.yourdomain.com` |
| `NS` | `t` (زیردامنه‌ی تونل) | `ns.yourdomain.com` | کل ترافیک تونل روی همین می‌آید |

**معیار پذیرش:**
```sh
dig +short NS t.yourdomain.com        # باید ns.yourdomain.com برگرداند
dig +short A ns.yourdomain.com        # باید IPِ VPS برگرداند
```
اگر برنگشت: TTL رکوردها را 300 بگذار و صبر کن (معمولاً < ۵ دقیقه). بدون این
دو رکورد **هیچ قدم بعدی معنا ندارد** — جلوتر نرو.

## ۲) نصب سرور (خودکار)

```sh
scp scripts/install-server.sh root@<VPS-IP>:/tmp/     # از مخزن
ssh root@<VPS-IP>
sh /tmp/install-server.sh --dry-run --domain t.yourdomain.com   # اول نقشه را ببین
sh /tmp/install-server.sh --domain t.yourdomain.com \
   --admin-listen 127.0.0.1:9000
```

نصب‌کننده خودش: باینری را از Release می‌گیرد، **SHA256 را fail-closed چک
می‌کند**، `server.json` را با PSK تازه‌تولیدشده در `/etc/artery/server.json`
(دسترسی 600) می‌نویسد، سرویس systemd را می‌سازد و فعال می‌کند، و اگر سرویس
بالا نیاید با لاگ fail می‌شود. `--admin-listen` سطح کنترل/آمار loopback را
هم اضافه می‌کند و توکنش را چاپ می‌کند — **توکن را به کاربر بده** (برای
`docs/ADMIN.md`).

پرچم‌های مهم: `--unattended` (بدون سؤال، همه‌چیز از env)، `--listen-tcp
0.0.0.0:5353` (ترنسپورت دوم)، `--psk <B64>` (PSK خودت)، `--force-config`،
`--version vX.Y.Z`، `--dry-run`.

**فایروال (اجباری):**
```sh
ufw allow 53/udp && ufw allow 53/tcp && ufw allow 22/tcp && ufw enable   # اگر ufw هست
```
+ در پنل کلاد (AWS/هتزنر/…) هم Security Group برای **UDP و TCP پورت ۵۳** باز
باشد. این پرتکرارترین «تونل کار نمی‌کند» است.

**معیار پذیرش (روی خود VPS):**
```sh
systemctl is-active artery                 # active
dig @127.0.0.1 t.yourdomain.com TXT        # جواب می‌دهد (حتی NXDOMAIN — مهم همین است که جواب بیاید)
journalctl -u artery -n 20 --no-pager      # بدون error
```
اگر `address in use` بود: یک DNS دیگر روی پورت ۵۳ است (`systemd-resolved` →
`DNSStubListener=no` در `/etc/systemd/resolved.conf` + `systemctl restart
systemd-resolved`).

## ۳) راستی‌آزمایی از بیرون + اسکن رزولور

از **داخل ایران** (یا هر جای دیگر) با باینری کلاینت:

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000 --save resolvers.json
```

- خطوطی که `tunnel=yes` دارند یعنی مسیر رمز تا سرور تو **اثباتاً** کار می‌کند
  (پروب ضد-replay). `max_query` کوچک‌ترین را یادداشت کن — `query_payload`
  کلاینت باید ≤ آن باشد (نوشتنش در config).
- در قطعی شدید: اول پریست‌ها — `--preset blackout` بانک ۷۵۴تایی رزولور ایران
  را می‌آورد؛ بعد اسکن، بعد ۲–۳ رزولور برتر را نگه دار.

**معیار پذیرش:** حداقل یک رزولور `tunnel=yes`. اگر صفر بود → بخش عیب‌یابی §۷.

## ۴) کلاینت ویندوز — GUI (بهترین تجربه)

1. از Releases: `artery-gui-windows-x86_64.exe` + `artery-windows-x86_64.exe`
   + SHA256SUMS را بگیر؛ هر دو را **در یک پوشه** بگذار (GUI موتور را کنار خودش
   جست‌وجو می‌کند — allowlist ثابت).
2. `artery-gui.exe` را اجرا کن (SmartScreen: More info → Run anyway؛ فایل را
   با `Get-FileHash` با SHA256SUMS چک کن). صفحه در مرورگر باز می‌شود، فقط
   روی `127.0.0.1` و با توکن per-launch.
3. پروفایل بساز: دامنه، PSK (یک‌بار ذخیره می‌شود و دیگر نمایش داده نمی‌شود)،
   رزولورها (خروجی `scan --save`)، پورت پراکسی، پریست.
4. **Connect** — GUI خودش `client.json` را می‌سازد (`status_json_path` هم
   ست است)، موتور را به‌عنوان پروسه‌ی فرزند بالا می‌آورد، نرخ‌ها و سلامت
   رزولورها را زنده نشان می‌دهد، و (اختیاری، per-profile) system proxy
   ویندوز را روی HTTP listener می‌گذارد و هنگام disconnect برمی‌گرداند.
5. داشبورد ترمینالی هم هست: `artery hud --config client.json` (نصب پروفایل
   Windows Terminal: `scripts/install-hud.ps1`).

**معیار پذیرش:** در GUI دایره سبز EST و نرخ‌ها عدد نشان می‌دهند؛ `curl
--socks5-hostname 127.0.0.1:1080 https://example.com` بدنه برمی‌گرداند؛ با
system proxy، مرورگر سایت باز می‌کند.

## ۵) کلاینت لینوکس / اندروید (Termux)

```sh
# لینوکس:
./artery client --config client.json --hud
# اندروید (Termux):
sh scripts/install-termux.sh
./artery client --config client.json --hud     # با termux-wake-lock و باتری Unrestricted
```
اپ‌های دیگر را به SOCKS `127.0.0.1:1080` یا HTTP `127.0.0.1:8080` وصل کن.
DNS برای کل سیستم: `dns_listen` را روشن کن و DNS اندروید را روی آن بگذار.

## ۶) اشتراک کانفیگ با دیگران

```sh
./artery share --config client.json          # artery://…
./artery share --config client.json --qr     # راهنمای رندر «آفلاین»
```
QR فقط با ابزار محلی (`qrencode -t ANSIUTF8`). **هرگز** لینک را در سایت/چتبات
QR نگذار — لینک حاوی PSK است. دریافت‌کننده: `artery import --link … --out
client.json` یا صفحه‌ی Import در artery-gui.

## ۷) عیب‌یابی (علامت → علت → اقدام)

| علامت | محتمل‌ترین علت | اقدام |
|---|---|---|
| scan: صفر رزولور `tunnel=yes` | رکورد DNS ناقص / پورت ۵۳ بسته / PSK اشتباه | §۱ را دوباره چک کن؛ از VPS: `dig @127.0.0.1 …`؛ فایروال/Security Group؛ PSK را از `/etc/artery/server.json` مقایسه کن |
| اسکن همه `tunnel=no` ولی یک رزولور جواب DNS می‌دهد | فقط رزولور جواب می‌دهد اما مسیر تونل بسته است | دامنه/NS را با `dig NS t.yourdomain.com` چک کن؛ `journalctl -u artery -f` موقع اسکن |
| کلاینت وصل ولی هیچ سایتی باز نمی‌شود | upstream مسدود / target فیلتر شده | `journalctl -u artery -f` موقع fetch؛ `allow_targets` خالی؟؛ یک target دیگر امتحان کن (`curl … http://example.com`) |
| همه چیز کار می‌کند، بعد از ~۱ ساعت قطع می‌شود | PSK چرخیده / session eviction | سمت سرور `max_sessions` و لاگ؛ کلاینت خودش re-HELLO می‌کند — لاگ کلاینت |
| سرور بالا نمی‌آید: `address in use` | systemd-resolved یا dnsmasq روی ۵۳ | `DNSStubListener=no` + restart (بالا §۲) |
| Termux وسط کار می‌میرد | Doze/battery | Battery Unrestricted + `termux-wake-lock` + foreground notification |

مرجع کامل: [docs/TROUBLESHOOTING.md](TROUBLESHOOTING.md) · راهنمای فارسی کاربر
عادی: [docs/GUIDE-FA.md](GUIDE-FA.md) · استقرار سرور:
[docs/DEPLOY.fa.md](DEPLOY.fa.md)

## ۸) قواعد امنیتی ایجنت (غیرقابل‌مذاکره)

1. PSK/توکن فقط بین تو و فایل کانفیگ؛ در لاگ/گزارش/پیام **فقط fingerprint**.
2. `server.json` = 600 و هرگز بدون `--force-config` بازنویسی نشود.
3. `admin_listen` فقط روی `127.0.0.1` و با توکن ≥ ۱۶ کاراکتر؛ هرگز روی 0.0.0.0.
4. کلید/QR از سایت‌های اینترنتی **ممنوع** — فقط ابزار آفلاین (`qrencode`).
5. آپدیت خودکار ممنوع؛ `artery update` فقط report-only است — قبل از اجرا به
   کاربر بگو.
6. هر تغییری در کانفیگ را قبل/بعد ثبت کن (چه چیزی، کجا، چرا) تا قابل برگشت باشد.

## ۹) چک‌لیست نهایی (همه سبز = مأموریت کامل)

- [ ] `dig NS t.yourdomain.com` → VPSِ تو
- [ ] `systemctl is-active artery` → active
- [ ] `dig @127.0.0.1 t.yourdomain.com TXT` → جواب می‌گیرد
- [ ] فایروال: UDP+TCP 53 باز (ufw + security group)
- [ ] اسکن از کلاینت: ≥ ۱ رزولور `tunnel=yes`
- [ ] `query_payload` ≤ کوچک‌ترین `max_query`
- [ ] curl از SOCKS جواب می‌گیرد
- [ ] GUI ویندوز (artery-gui) وصل است و نرخ زنده دارد
- [ ] PSK/توکن در هیچ لاگ یا پیامی نیست (فقط fingerprint)
