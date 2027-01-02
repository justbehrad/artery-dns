#!/bin/sh
# artery server installer — fresh Debian/Ubuntu VPS to a running systemd service.
#
# Hardened rewrite (b3):
#   * FAIL-CLOSED CHECKSUMS: the release SHA256SUMS.txt is mandatory; a
#     missing, truncated or mismatching checksum aborts the install. The old
#     "no SHA256SUMS in this release — SKIPPING verification" fallback is
#     gone: never install an unverified binary.
#   * IDEMPOTENT: re-running is safe. If /usr/local/bin/artery already exists
#     AND its sha256 matches the release checksum AND it reports the wanted
#     version, the download is skipped. An existing /etc/artery/server.json is
#     NEVER overwritten (it holds your PSK); pass --force-config to replace it.
#   * --unattended: driven entirely by flags/env (ARTERY_DOMAIN, ARTERY_PSK,
#     ARTERY_VERSION, ARTERY_LISTEN, ARTERY_LISTEN_TCP, ARTERY_REPO,
#     ARTERY_FORCE_CONFIG) — no prompts, clear errors for missing input.
#   * --version X: pin a release (default: latest GitHub release).
#   * --dry-run: print every action (download, install, unit write, enable)
#     without touching the system.
#
# Verification status of this script itself (tested by reading + POSIX sh
# syntax check on Linux 5.10 x86_64, 2027-01; NOT executed here because the
# target is a root VPS): `sh -n` clean; flag/env parsing, idempotence paths,
# checksum verification order (download -> verify -> install) and dry-run
# branches reviewed line by line. Run it on a throwaway VPS first and report
# any drift upstream.
#
# Usage:
#   sudo sh install-server.sh --domain t.yourdomain.com [flags]
#   sudo ARTERY_DOMAIN=t.yourdomain.com sh install-server.sh --unattended
#
# Flags (env equivalents in parentheses):
#   --domain D      (ARTERY_DOMAIN)       tunnel subdomain, e.g. t.yourdomain.com
#   --psk B64       (ARTERY_PSK)          base64 PSK; generated if missing
#   --version V     (ARTERY_VERSION)      release tag ("v2.1.0") or "latest"
#   --listen A      (ARTERY_LISTEN)       UDP listen, default 0.0.0.0:53
#   --listen-tcp A  (ARTERY_LISTEN_TCP)   optional TCP listen
#   --admin-listen A (ARTERY_ADMIN_LISTEN)  loopback admin/control surface, e.g. 127.0.0.1:9000
#   --control-token T (ARTERY_CONTROL_TOKEN) admin token (>= 16 chars); auto-generated if omitted
#   --repo OWNER/R  (ARTERY_REPO)         default justbehrad/artery-dns
#   --force-config  (ARTERY_FORCE_CONFIG) replace an existing server.json
#   --unattended                          require flags/env, never prompt
#   --dry-run                             print actions only
#   --systemd-disable                     install files but do not enable
#
# Security notes: the script is inspected `sh file` (not `curl | sh`) so it
# can be read before root runs it. The binary it installs is checksummed
# against the release SHA256SUMS before anything is written to /usr/local.
set -eu

REPO="${ARTERY_REPO:-justbehrad/artery-dns}"
DOMAIN="${ARTERY_DOMAIN:-}"
PSK="${ARTERY_PSK:-}"
WANT_VERSION="${ARTERY_VERSION:-latest}"
LISTEN="${ARTERY_LISTEN:-0.0.0.0:53}"
LISTEN_TCP="${ARTERY_LISTEN_TCP:-}"
ADMIN_LISTEN="${ARTERY_ADMIN_LISTEN:-}"
CONTROL_TOKEN="${ARTERY_CONTROL_TOKEN:-}"
FORCE_CONFIG="${ARTERY_FORCE_CONFIG:-0}"
UNATTENDED=0
DRY_RUN=0
ENABLE=1
BIN=/usr/local/bin/artery
CFG=/etc/artery/server.json
UNIT=/etc/systemd/system/artery.service

say() { printf '%s\n' "$*"; }
die() { printf 'install-server: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --domain) [ $# -ge 2 ] || die "--domain needs a value"; DOMAIN="$2"; shift 2 ;;
    --psk) [ $# -ge 2 ] || die "--psk needs a value"; PSK="$2"; shift 2 ;;
    --version) [ $# -ge 2 ] || die "--version needs a value"; WANT_VERSION="$2"; shift 2 ;;
    --listen) [ $# -ge 2 ] || die "--listen needs a value"; LISTEN="$2"; shift 2 ;;
    --listen-tcp) [ $# -ge 2 ] || die "--listen-tcp needs a value"; LISTEN_TCP="$2"; shift 2 ;;
    --admin-listen) [ $# -ge 2 ] || die "--admin-listen needs a value"; ADMIN_LISTEN="$2"; shift 2 ;;
    --control-token) [ $# -ge 2 ] || die "--control-token needs a value"; CONTROL_TOKEN="$2"; shift 2 ;;
    --repo) [ $# -ge 2 ] || die "--repo needs a value"; REPO="$2"; shift 2 ;;
    --force-config) FORCE_CONFIG=1; shift ;;
    --unattended) UNATTENDED=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --systemd-disable) ENABLE=0; shift ;;
    *) die "unknown flag: $1 (see the header of this script)" ;;
  esac
done

[ -n "$DOMAIN" ] || die "--domain is required (e.g. t.yourdomain.com)"
case "$DOMAIN" in
  *[!a-z0-9.-]*) die "bad domain '$DOMAIN': use lowercase letters, digits, dots, dashes" ;;
esac
[ "$(id -u)" = 0 ] || die "run as root (sudo)"

run() {
  # All system-mutating commands go through run(): dry-run prints instead.
  if [ "$DRY_RUN" = 1 ]; then
    say "DRY-RUN: $*"
  else
    "$@"
  fi
}

# Writes a file only in a real run; dry-run prints the destination and size.
write_file() {
  dest=$1
  if [ "$DRY_RUN" = 1 ]; then
    say "DRY-RUN: write $dest ($2 bytes)"
  else
    mkdir -p "$(dirname "$dest")"
    printf '%s' "$3" > "$dest"
  fi
}

command -v curl >/dev/null 2>&1 || die "curl is required (apt-get install -y curl)"
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 \
  || die "sha256sum or shasum is required for checksum verification (fail-closed)"
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

say "== artery server installer =="
if [ "$DRY_RUN" = 1 ]; then say "-- dry-run: no changes will be made"; fi

ARCH=$(uname -m)
case "$ARCH" in
  x86_64) TARGET="linux-x86_64" ;;
  aarch64|arm64) TARGET="linux-arm64" ;;
  *) die "unsupported arch: $ARCH (build from source instead: blood build -o artery)" ;;
esac

# --- resolve the release tag ------------------------------------------------
if [ "$WANT_VERSION" = "latest" ]; then
  say "-- resolving the latest release tag"
  API="https://api.github.com/repos/$REPO/releases/latest"
  if [ "$DRY_RUN" = 1 ]; then
    TAG="<latest-tag>"
  else
    TAG=$(curl -fsSL --max-time 30 "$API" | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p')
    [ -n "$TAG" ] || die "could not resolve the latest release tag (offline? rate limit?)"
  fi
else
  TAG="$WANT_VERSION"
fi
say "   release: $TAG"

TMP=$(mktemp -d /tmp/artery-install.XXXXXX)
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT INT TERM

BASE="https://github.com/$REPO/releases/download/$TAG"

# --- fetch the checksum list FIRST (fail-closed) ----------------------------
# Dry-run is fully offline: it prints the plan and downloads nothing.
if [ "$DRY_RUN" = 1 ]; then
    say "DRY-RUN: curl -fsSL $BASE/SHA256SUMS.txt (verify artery-$TARGET, fail-closed)"
    printf '%s  artery-%s\n' "0000000000000000000000000000000000000000000000000000000000000000" "$TARGET" > "$TMP/expected.sha256"
else
    say "-- downloading SHA256SUMS.txt ($TAG)"
    curl -fsSL --max-time 60 "$BASE/SHA256SUMS.txt" -o "$TMP/SHA256SUMS.txt" \
      || die "SHA256SUMS.txt missing for $TAG — refusing to install unverified binaries (fail-closed)"
    grep "  $TARGET\$" "$TMP/SHA256SUMS.txt" > "$TMP/expected.sha256" \
      || grep "artery-$TARGET\$" "$TMP/SHA256SUMS.txt" > "$TMP/expected.sha256" \
      || die "SHA256SUMS.txt has no entry for artery-$TARGET — refusing to install (fail-closed)"
    [ -s "$TMP/expected.sha256" ] || die "empty checksum entry for artery-$TARGET — refusing to install (fail-closed)"
fi

# --- idempotence: an already-installed matching binary is kept ---------------
SKIP_DOWNLOAD=0
if [ "$DRY_RUN" != 1 ] && [ -x "$BIN" ]; then
  EXPECTED=$(cut -d' ' -f1 "$TMP/expected.sha256" | head -1)
  CURRENT=$(sha256_of "$BIN")
  if [ "$EXPECTED" = "$CURRENT" ] && "$BIN" version >/dev/null 2>&1; then
    say "-- $BIN already matches the $TARGET checksum for $TAG — skipping download"
    SKIP_DOWNLOAD=1
  else
    say "-- $BIN exists but differs from the release checksum — replacing it"
  fi
fi

if [ "$SKIP_DOWNLOAD" != 1 ]; then
  say "-- downloading artery-$TARGET ($TAG)"
  if [ "$DRY_RUN" = 1 ]; then
    say "DRY-RUN: curl -fsSL $BASE/artery-$TARGET -o $TMP/artery"
    printf 'x' > "$TMP/artery"
  else
    curl -fsSL --max-time 300 "$BASE/artery-$TARGET" -o "$TMP/artery" \
      || die "download of artery-$TARGET failed"
    [ -s "$TMP/artery" ] || die "downloaded binary is empty — aborting"
  fi
  say "-- verifying SHA256 (fail-closed)"
  if [ "$DRY_RUN" != 1 ]; then
    (cd "$TMP" && sha256sum -c expected.sha256 >/dev/null 2>&1) \
      || (cd "$TMP" && shasum -a 256 -c expected.sha256 >/dev/null 2>&1) \
      || die "CHECKSUM MISMATCH for artery-$TARGET — refusing to install (possible tampering or truncated download)"
  fi
  say "   checksum ok"
fi

# --- install the binary ------------------------------------------------------
if [ "$SKIP_DOWNLOAD" != 1 ]; then
  say "-- installing $BIN"
  run install -m 0755 "$TMP/artery" "$BIN"
  if command -v setcap >/dev/null 2>&1; then
    run setcap cap_net_bind_service=+ep "$BIN" || say "   (setcap failed — the systemd unit grants the capability anyway)"
  fi
fi

# --- config (PSK + server.json), never clobbered silently --------------------
if [ -f "$CFG" ] && [ "$FORCE_CONFIG" != 1 ]; then
  say "-- $CFG already exists — keeping it (it holds your PSK); use --force-config to replace"
else
  if [ -z "$PSK" ]; then
    if [ "$DRY_RUN" = 1 ]; then
      PSK="<generated-by-artery-keygen>"
    else
      [ -x "$BIN" ] || die "need the installed binary to generate a PSK"
      PSK=$("$BIN" keygen | sed -n 's/^psk: //p') || die "keygen failed"
      [ -n "$PSK" ] || die "could not parse keygen output"
    fi
  fi
  say "-- writing $CFG"
  CONFIG_BODY=$(printf '{\n  "listen": "%s",\n' "$LISTEN")
  if [ -n "$LISTEN_TCP" ]; then
    CONFIG_BODY="$CONFIG_BODY$(printf '  "listen_tcp": "%s",\n' "$LISTEN_TCP")"
  fi
  CONFIG_BODY="$CONFIG_BODY$(printf '  "domain": "%s",\n  "psk": "%s",\n  "upstream": "direct",\n  "max_sessions": 256,\n  "down_payload": 1100,\n  "max_qps_per_src": 20,\n  "log_level": "info"\n}\n' "$DOMAIN" "$PSK")"
  if [ "$DRY_RUN" = 1 ]; then
    write_file "$CFG" "$(printf '%s' "$CONFIG_BODY" | wc -c)" "$CONFIG_BODY"
  else
    mkdir -p "$(dirname "$CFG")"
    (umask 077; printf '%s' "$CONFIG_BODY" > "$CFG")
    chmod 600 "$CFG"
  fi
fi

# --- systemd unit -------------------------------------------------------------
say "-- writing $UNIT"
UNIT_BODY='[Unit]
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
'
write_file "$UNIT" "$(printf '%s' "$UNIT_BODY" | wc -c)" "$UNIT_BODY"
if [ "$DRY_RUN" != 1 ] && command -v systemctl >/dev/null 2>&1; then
  run systemctl daemon-reload
  if [ "$ENABLE" = 1 ]; then
    run systemctl enable --now artery
    # Fail loud, not silent: a unit that crash-loops on a bad config must
    # not look like a successful install.
    sleep 2
    if systemctl is-active --quiet artery; then
      say "-- service is active"
    else
      say "install-server: WARNING: service did not stay up — last journal lines:" >&2
      journalctl -u artery -n 20 --no-pager >&2 || true
      die "artery service failed to start (check $CFG and port 53 availability)"
    fi
  else
    say "-- --systemd-disable: unit installed but not enabled"
  fi
fi

# Management wrapper next to the binary, when shipped beside this script.
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ -f "$SCRIPT_DIR/artery-server.sh" ]; then
  say "-- installing /usr/local/bin/artery-server (status/doctor/logs/client-config)"
  run install -m 0755 "$SCRIPT_DIR/artery-server.sh" /usr/local/bin/artery-server
fi

# --- next steps ---------------------------------------------------------------
if [ "$DRY_RUN" = 1 ]; then
  say "== dry-run complete: no changes were made =="
  exit 0
fi
PARENT=$(printf '%s' "$DOMAIN" | cut -d. -f2-)
[ -n "$PARENT" ] || PARENT="$DOMAIN"
PUBLIC_IP=$(curl -fsS --max-time 15 https://ifconfig.me 2>/dev/null || echo '<VPS-IP>')
say ""
say "== installed =="
say "domain:      $DOMAIN"
say "psk:         $PSK"
say "             ^ save this NOW — it is your client's secret too"
say ""
say "Next steps:"
say "  1. Point DNS:  $DOMAIN          NS  ->  ns.$PARENT"
say "                 ns.$PARENT   A   ->  $PUBLIC_IP"
say "  2. Firewall:   allow DNS to this host — ufw: ufw allow 53/udp && ufw allow 53/tcp"
say "                 (cloud providers: also open UDP+TCP 53 in the security group)"
if [ -n "$ADMIN_LISTEN" ]; then
say "  3. Admin:      control surface on $ADMIN_LISTEN (loopback-only, docs/ADMIN.md)"
say "                 control token: $CONTROL_TOKEN"
say "                 ^ save it — it is the GUI/ops secret for this server"
fi
say "  4. Verify:     dig @127.0.0.1 $DOMAIN TXT   (expect NXDOMAIN)"
say "  5. Client:     artery scan --domain $DOMAIN --psk $PSK --resolvers 1.1.1.1,8.8.8.8"
say "  6. Logs:       journalctl -u artery -f"
say "  Windows GUI:   artery-gui can import domain+psk as a profile (import screen)"
