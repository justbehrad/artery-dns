# استقرار سرور آرتری (نسخه ۲)

راهنمای انگلیسی کامل: [DEPLOY.md](DEPLOY.md). این سند خلاصه فارسی همان مراحل است.

## ۱. چه چیزهایی لازم دارید

- یک VPS بیرون از شبکه فیلترشده (یک هسته و ۵۱۲ مگابایت رم کافی است).
- یک دامنه در اختیار شما. مثال‌ها: `yourdomain.com`.
- پورت ۵۳/UDP آزاد (یا DNAT از ۵۳). اختیاری: لیسنر TCP برای ترنسپورت TCP.

راه میان‌بر: `scripts/install-server.sh` مراحل ۲ تا ۵ را روی VPS تازه خودکار
می‌کند؛ با Docker هم `docker compose up -d` کافی است.

## ۲. رکوردهای DNS (در پنل دامنه)

زیردامنه‌ای را delegate کنید تا کوئری‌هایش از رزولورهای دنیا به سرور شما برسند:

```
ns.yourdomain.com.        A      <آی‌پی VPS شما>
t.yourdomain.com.         NS     ns.yourdomain.com.
```

- زیردامنه تونل را **کوتاه** نگه دارید (`t.`) — هر بایت دامنه یعنی یک بایت
  کمتر payload در هر کوئری.
- قبل از هر کاری تأیید کنید:

```sh
dig +short NS t.yourdomain.com        # → ns.yourdomain.com.
dig +short A ns.yourdomain.com        # → آی‌پی VPS
```

## ۳. ساخت کلید

```sh
./artery keygen
# psk: <base64…>       ← همین کلید در سرور و کلاینت؛ مثل رمز عبور نگه دارید
```

برای چند کاربر، در `server.json` چند ورودی با نام در `psks` بگذارید (هر ورودی
key_id خودش را دارد و سشن‌ها از هم ایزوله هستند). چرخش کلید: کلید جدید را
اضافه کنید، کاربران را مهاجرت دهید، بعد کلید قدیمی را حذف کنید.

## ۴. اجرای سرور

```sh
sudo setcap cap_net_bind_service=+ep ./artery
./artery server --domain t.yourdomain.com --psk <PSK> --listen 0.0.0.0:53 \
  --listen-tcp 0.0.0.0:5353
```

- `--upstream direct` (پیش‌فرض): سرور مقصد موردنظر برنامه را شماره‌گیری
  می‌کند — پراکسی کامل، تحلیل DNS روی VPS (بدون نشتی).
- `--upstream tcp:127.0.0.1:22`: همه استریم‌ها به یک مقصد ثابت رله می‌شوند.
- `allow_targets` / `blocked_targets`: فیلتر مقصد برای سرور چند-کاربره.

تست سلامت از لپ‌تاپ (پاسخ NXDOMAIN طبیعی است — یعنی endpoint شبیه یک NS
آرام به‌نظر می‌رسد):

```sh
dig @<آی‌پی VPS> t.yourdomain.com TXT
```

### سرویس systemd

`/etc/systemd/system/artery.service`:

```ini
[Unit]
Description=artery DNS tunnel server
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/artery server --config /etc/artery/server.json
Restart=always
RestartSec=3
AmbientCapabilities=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
DynamicUser=yes

[Install]
WantedBy=multi-user.target
```

تنظیمات سرور (`/etc/artery/server.json` — نسخه کامل در `examples/server.json`):

```json
{
  "listen": "0.0.0.0:53",
  "listen_tcp": "0.0.0.0:5353",
  "domain": "t.yourdomain.com",
  "psk": "<PSK base64>",
  "max_sessions": 256,
  "down_payload": 1100,
  "max_qps_per_src": 20,
  "log_level": "info"
}
```

```sh
sudo systemctl enable --now artery
journalctl -u artery -f
```

مانیتورینگ رایگان: مانیتور **UDP** در UptimeRobot روی `ns.yourdomain:53` +
dead-man ping از healthchecks.io داخل سرور.

## ۵. سمت کلاینت

```sh
./artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file resolvers.txt --timeout 2000
```

`resolvers.txt` را از رزولورهایی بسازید که `tunnel=yes` داده‌اند — ترکیبی از
رزولورهای عمومی (1.1.1.1، 8.8.8.8، 9.9.9.9)، رزولور ISP خودتان و حداقل یک
ورودی `tcp://`. مقدار `query_payload` را برابر یا کوچک‌تر از کوچک‌ترین
`max_query` بگذارید؛ کلاینت مقادیر غیرمجاز را در شروع رد می‌کند و بیشینه را
می‌گوید.

```sh
./artery client --config client.json
curl --socks5-hostname 127.0.0.1:1080 https://ifconfig.me   # → آی‌پی VPS
```

سرویس کلاینت (واحد user بدون نیاز به root) و تنظیم اندروید (Termux + برنامه
جفت SOCKS) در [DEPLOY.md](DEPLOY.md) بخش ۵ آمده است.

## ۶. تنظیم برای شبکه‌های خصمانه

- سکوت روی UDP 53؟ حداقل یک ورودی `tcp://` در لیست بگذارید (بعد از ۴ دور
  بی‌پاسخ، fallback خودکار فعال می‌شود) یا `listen_tcp` سرور را روشن کنید.
- مسیرهای MTU کوچک؟ `query_payload` را تا `max_query` اسکنر پایین بیاورید.
- رزولورهای محدودکننده نرخ؟ `window` را کم، `poll_ms` را زیاد کنید یا به
  `roundrobin`/`aggregate` بروید.
- الگوی اندازه کوئری‌ها؟ `pad_pow2` (پیش‌فرض روشن) اندازه‌ها را به سطل‌های
  توان‌دو می‌برد؛ `compress` دانلودهای سبک HTTP را کوچک می‌کند.

## ۷. نکات عملیاتی

- هر PSK یک دامنه اعتماد است؛ با `psks` می‌توانید یک کاربر را بدون ری‌استارت
  حذف کنید.
- سرور حداکثر `max_sessions` را نگه می‌دارد (قدیمی‌ها تخلیه می‌شوند)؛ سشن
  بیکار بعد از ۳ دقیقه از بین می‌رود؛ `max_qps_per_src` هر منبع را پیش از
  رمزگشایی مهار می‌کند.
- `artery update` فقط Release های گیت‌هاب را چک می‌کند (خودش هیچ‌چیز دانلود یا
  اجرا نمی‌کند)؛ قبل از تعویض باینری SHA256SUMS را تأیید کنید.
