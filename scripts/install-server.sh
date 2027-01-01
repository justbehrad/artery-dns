#!/bin/sh
# artery server installer — fresh Debian/Ubuntu VPS to a running systemd service.
# Fetches the latest release binary, verifies its SHA256 against the release's
# SHA256SUMS.txt, installs a systemd unit, and prints the next steps.
#
# Usage:
#   sudo sh install-server.sh --domain t.yourdomain.com [--listen 0.0.0.0:53] \
#        [--listen-tcp 0.0.0.0:5353] [--psk <BASE64>] [--repo OWNER/REPO]
#
# The PSK is generated with artery keygen if not provided and printed ONCE —
# store it in your client config immediately.
set -eu

REPO="justbehrad/artery-dns"
DOMAIN=""
LISTEN="0.0.0.0:53"
LISTEN_TCP=""
PSK=""
BIN=/usr/local/bin/artery
CFG=/etc/artery/server.json

say() { printf '%s\n' "$*"; }
die() { printf 'install-server: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --domain) DOMAIN="$2"; shift 2 ;;
    --listen) LISTEN="$2"; shift 2 ;;
    --listen-tcp) LISTEN_TCP="$2"; shift 2 ;;
    --psk) PSK="$2"; shift 2 ;;
    --repo) REPO="$2"; shift 2 ;;
    *) die "unknown flag: $1" ;;
  esac
done
[ -n "$DOMAIN" ] || die "--domain is required (e.g. t.yourdomain.com)"
[ "$(id -u)" = 0 ] || die "run as root (sudo)"

say "== artery server installer =="
command -v curl >/dev/null || apt-get update && apt-get install -y curl >/dev/null

say "-- fetching latest release metadata"
API="https://api.github.com/repos/$REPO/releases/latest"
TAG=$(curl -fsSL "$API" | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p')
[ -n "$TAG" ] || die "could not resolve the latest release tag"
say "   latest release: $TAG"

ARCH=$(uname -m)
case "$ARCH" in
  x86_64) TARGET="linux-x86_64" ;;
  aarch64|arm64) TARGET="linux-arm64" ;;
  *) die "unsupported arch: $ARCH" ;;
esac

say "-- downloading artery-$TARGET ($TAG)"
TMP=$(mktemp -d)
curl -fsSL "https://github.com/$REPO/releases/download/$TAG/artery-$TARGET" -o "$TMP/artery"
curl -fsSL "https://github.com/$REPO/releases/download/$TAG/SHA256SUMS.txt" -o "$TMP/SHA256SUMS.txt" || true
if [ -s "$TMP/SHA256SUMS.txt" ]; then
  say "-- verifying SHA256"
  (cd "$TMP" && grep "artery-$TARGET" SHA256SUMS.txt | sha256sum -c - >/dev/null) \
    || die "checksum mismatch — refusing to install (possible tampering)"
else
  say "   (no SHA256SUMS in this release — SKIPPING verification, report it upstream)"
fi

install -m 0755 "$TMP/artery" "$BIN"
setcap cap_net_bind_service=+ep "$BIN" 2>/dev/null || say "   (setcap unavailable — the unit grants the capability anyway)"
rm -rf "$TMP"

say "-- generating config"
mkdir -p /etc/artery
if [ -z "$PSK" ]; then
  PSK=$("$BIN" keygen | sed -n 's/^psk: //p')
fi
{
  printf '{\n  "listen": "%s",\n' "$LISTEN"
  if [ -n "$LISTEN_TCP" ]; then printf '  "listen_tcp": "%s",\n' "$LISTEN_TCP"; fi
  printf '  "domain": "%s",\n' "$DOMAIN"
  printf '  "psk": "%s",\n' "$PSK"
  printf '  "upstream": "direct",\n  "max_sessions": 256,\n  "down_payload": 1100,\n  "max_qps_per_src": 20,\n  "log_level": "info"\n}\n'
} > "$CFG"
chmod 600 "$CFG"

say "-- installing systemd unit"
cat > /etc/systemd/system/artery.service <<'UNIT'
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
UNIT
systemctl daemon-reload
systemctl enable --now artery

say ""
say "== installed =="
say "domain:      $DOMAIN"
say "psk:         $PSK"
say "             ^ save this NOW — it is your client's secret too"
say ""
say "Next steps:"
say "  1. Point DNS:  $DOMAIN  NS  ->  ns.$(printf '%s' "$DOMAIN" | cut -d. -f2-)"
say "                 ns.$(printf '%s' "$DOMAIN" | cut -d. -f2-)  A   ->  $(curl -fsS https://ifconfig.me 2>/dev/null || echo '<VPS-IP>')"
say "  2. Verify:     dig @127.0.0.1 $DOMAIN TXT   (expect NXDOMAIN)"
say "  3. Client:     artery scan --domain $DOMAIN --psk $PSK --resolvers 1.1.1.1,8.8.8.8"
say "  4. Logs:       journalctl -u artery -f"
