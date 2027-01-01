# Free infrastructure recipes for artery

Every recipe here is zero-cash-cost at the time of writing (**2027-01**).
Free tiers change without notice — each section ends with an explicit
"verify before relying on it" note. Availability statements are honest about
what was and was not verified: items marked **unverified-here** are based on
publicly documented offerings, not a live sign-up by this document's author.

Do not stack all of your tunnel on free services if lives depend on it —
free tiers are reclaimed, rate-limited and sometimes discontinued. The right
use: a bootstrap/backup endpoint, a test rig, or the first hop while you save
for a $4/mo VPS.

## 1. A free domain

### Options

| option | what you get | catch |
|---|---|---|
| **eu.org** | a free `yourname.eu.org` subdomain with full NS control, for keeps | approval is manual and can take days to weeks |
| **DigitalPlat US.KG** (FreeDomain) | a free `yourname.us.kg` domain, works with any DNS provider | newer service; Abuse-claims handling is less battle-tested |
| your own `TLD` alternatives | Freenom-style registrars | avoid — repeated fraud/blacklist waves made their domains untrustworthy |

### Steps (eu.org)

1. Apply at `nic.eu.org` with a real name and email; set (or later add) the
   DNS servers you will use (Cloudflare's, from §2).
2. Wait for the manual approval email.
3. Once approved, manage NS entries like any registrar domain.

### Steps (DigitalPlat)

1. Sign up at the DigitalPlat FreeDomain dashboard, request a `*.us.kg`
   domain, pass the identity check they require.
2. Point the domain's NS records at your DNS provider (§2).

**Cost:** 0. **Risks:** approval delay (eu.org); the whole "free domain" layer
is a single point of polite failure — if the provider folds, every record you
built on it dies with it. A tunnel domain that changes weekly trains your
users into clicking links you did not send; rotate carefully.

**Verify before relying on it (unverified-here, 2027-01):** both programs were
alive and documented when this was written; confirm the signup flow and any
per-country restrictions before you promise the domain to other people.

## 2. Cloudflare free DNS as the parent zone

1. Add your domain (eu.org, us.kg, or a paid one) to Cloudflare's free plan.
2. Cloudflare assigns two nameservers (`aaa.ns.cloudflare.com`,
   `bbb.ns.cloudflare.com`) — enter those at the domain provider.
3. Inside Cloudflare, create the two records artery needs (§DEPLOY):

   ```
   ns.yourdomain.com.   A     <VPS IP>
   t.yourdomain.com.    NS    ns.yourdomain.com.
   ```

4. Set the `NS` delegation record's TTL low (300) while testing.

**Cost:** 0 (free plan; DNS hosting and record counts are generous).
**Risks:** Cloudflare terminates free service for sanctioned/abuse-flagged
zones, and its NS answers can be blocked by the censoring network like any
other resolver traffic — your *tunnel* does not go through Cloudflare (queries
go to recursive resolvers, which forward to your NS), but the *delegation*
does. A cheap second DNS provider (or running the parent zone on your own NS)
is the honest redundancy.

**Verify before relying on it (unverified-here):** free-plan limits and the
delegation flow are documented; test that a `dig +short NS t.yourdomain.com`
from inside the target country answers through public resolvers before
distributing configs.

## 3. Oracle Cloud Always Free VPS

1. Create an Oracle Cloud account (requires a credit card for identity —
   charged nothing on Always Free; people report failed verifications on some
   card types/regions).
2. Create an instance with the **A1.Flex (Ampere ARM)** shape — Always Free
   includes 4 OCPUs and 24 GB RAM total, which is far more than artery needs
   (use 1 OCPU / 1–2 GB, or split across two small instances).
3. Choose an Ubuntu/Debian image, download your SSH key, open UDP/53 (and
   TCP/5353 if used) in the VCN security list AND the host firewall.
4. Install artery's `linux-arm64` release binary (the install-server.sh
   handles aarch64), run `artery server`, create the `A`/`NS` records from §2.

**Cost:** 0 (Always Free tier). **Risks — read this:** Oracle reclaims
**idle** Always Free instances (documented policy: idle A1 capacity can be
stopped and eventually reclaimed). A DNS tunnel with light traffic can look
idle to Oracle's heuristics — keep the instance from falling into "idle" (a
tiny cron writing a file, or any sustained CPU/IO) and keep backups of your
config. Accounts inactive for long periods are also subject to termination of
the whole tenancy. Never make Oracle your only endpoint if the tunnel is
critical.

**Verify before relying on it (unverified-here, 2027-01):** the Always Free
shape list and reclamation rules are Oracle's documented policy; card-region
sign-up quirks change often — test with a disposable workload first.

## 4. GitHub Releases for binaries

Already artery's default distribution channel: CI attaches
`artery-linux-x86_64`, `artery-linux-arm64`, `artery-macos-arm64`,
`artery-windows-x86_64` plus `SHA256SUMS.txt` to each release.

1. Grab the matching binary and the checksum list:

   ```sh
   curl -fsSLO https://github.com/justbehrad/artery-dns/releases/download/vX.Y.Z/artery-linux-x86_64
   curl -fsSLO https://github.com/justbehrad/artery-dns/releases/download/vX.Y.Z/SHA256SUMS.txt
   sha256sum -c SHA256SUMS.txt    # must say OK before you run anything
   ```

2. On censored networks GitHub itself is throttled or intermittent — mirror
   the two files somewhere else (another VPS, a gist, an object store) after
   verifying checksums.

**Cost:** 0. **Risks:** distribution, not secrecy — a Release never carries
your PSK; configs do. Do not put server.json or share links in issues,
gists, or releases.

**Verify before relying on it:** checksum verification is the contract; if
`SHA256SUMS.txt` is missing for a release, treat the release as broken and
report it — never "just run it".

## 5. Cloudflare Worker on your own domain (config bootstrap)

The problem: users need `client.json`/`artery://` links, and hosting them on
random static hosts is either blocked or leaks the PSK to the host's URL
space. A Cloudflare Worker gives you an HTTPS endpoint you control.

1. Write a tiny worker: it answers only on a long secret path and returns the
   share link or client.json text.

   ```js
   export default {
     async fetch(req) {
       const url = new URL(req.url);
       if (url.pathname !== "/" + SECRET_PATH) return new Response("nope", { status: 404 });
       return new Response(CLIENT_JSON_TEXT, {
         headers: { "content-type": "application/json" },
       });
     },
   };
   ```

2. Deploy it, then attach a **route on your own domain**
   (`bootstrap.yourdomain.com/*`) — NOT the default `*.workers.dev`
   subdomain: workers.dev is commonly blocked on Iranian networks, while a
   custom domain rides your normal (uncensored) DNS path.
3. Rotate `SECRET_PATH` when a phone is lost; the path is the only auth.
4. Even better: serve an `artery://` link and let users run
   `artery import --link ... --out client.json` instead of pasting JSON.

**Cost:** 0 (free tier: 100k requests/day, plenty for a bootstrap).
**Risks:** the secret path travels in URLs — treat it as semi-public; anyone
with the URL reads the config (which contains the PSK). Prefer per-user paths
plus short lifetime, and rotate after wide sharing. Workers custom domains
require the domain's DNS to be on Cloudflare (§2 anyway).

**Verify before relying on it (unverified-here, 2027-01):** free-tier limits
and workers.dev blocking patterns change; test from the target network before
publishing the URL to a group chat.

## 6. Free monitoring: UptimeRobot UDP + healthchecks.io dead-man switch

1. **UptimeRobot** (free plan includes a small number of monitors, UDP among
   the supported types): create a UDP monitor on `ns.yourdomain.com:53`. It
   tells you the NS stopped answering *from the outside* — the exact signal a
   blackout or an Oracle reclaim produces. Set the alert to email/Telegram.
2. **healthchecks.io** (free dead-man switch): create a check; on your VPS add
   a cron/daemon timer that pings its URL every few minutes:

   ```cron
   */5 * * * * /usr/local/bin/artery check --domain t.yourdomain.com \
     --psk <PSK> --resolvers 1.1.1.1,8.8.8.8 --quiet \
     && curl -fsS https://hc-ping.com/<uuid> > /dev/null
   ```

   healthchecks.io alerts when pings STOP — the complement of UptimeRobot
   (outside-in vs inside-out). `artery check` exits non-zero when the tunnel
   path is dead, so the ping only lands while the tunnel truly works.

**Cost:** 0 on both free tiers. **Risks:** monitoring runs from outside the
censored network — it proves the server lives, not that your users can reach
it during a blackout; keep expectations separate. `--quiet`-style log levels:
check your binary's flag set (`artery check --help`); cron output should stay
small enough for email.

**Verify before relying on it (unverified-here, 2027-01):** free monitor
counts and UDP support are the documented tiers at writing time; confirm in
the dashboard before you depend on alerts.

---

## The honest summary

Free infra is good for: bootstrapping, experimenting, a backup endpoint, and
learning the drill while everything still works. It is bad as the only pillar
of a tunnel people rely on during a real blackout. The failure pattern to
avoid: three free services chained so that one quiet ToS email takes the
whole thing down on the worst possible day. Pay for the VPS; keep the free
parts for resilience and monitoring.
