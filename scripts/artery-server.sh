#!/bin/sh
# artery-server.sh — one-command server management for a fresh VPS.
#
#   sudo sh artery-server.sh install --domain t.yourdomain.com
#   sudo sh artery-server.sh status | doctor | logs | restart
#   sudo sh artery-server.sh update [--version v2.1.0]
#   sudo sh artery-server.sh client-config     # print a ready client.json
#   sudo sh artery-server.sh keygen            # print a fresh PSK
#   sudo sh artery-server.sh uninstall [--purge]
#
# `install`/`update` delegate to install-server.sh (sibling file when
# present, otherwise downloaded over HTTPS from the repo — its SHA-256 is
# printed before it runs; the binary it installs is checksum-verified
# fail-closed against the release SHA256SUMS.txt). Config at
# /etc/artery/server.json is never overwritten by install/update, and
# uninstall keeps it unless --purge is given.
set -eu

BIN=/usr/local/bin/artery
CFG=/etc/artery/server.json
UNIT=artery
REPO="${ARTERY_REPO:-justbehrad/artery-dns}"
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

say() { printf '%s\n' "$*"; }
die() { printf 'artery-server: %s\n' "$*" >&2; exit 1; }
need_root() { [ "$(id -u)" = 0 ] || die "run as root (sudo sh artery-server.sh $1)"; }

usage() {
    say "usage: artery-server.sh <command> [flags]"
    say "  install --domain D [--psk K] [--version V] [--listen A] [--listen-tcp A]"
    say "  update [--version V]        re-run the installer (config is kept)"
    say "  start|stop|restart|status   systemd service control"
    say "  logs [-n LINES]             follow the journal"
    say "  doctor                      check binary/config/ports/DNS/service"
    say "  client-config               print client.json for this server"
    say "  keygen                      print a fresh PSK"
    say "  uninstall [--purge]         remove service+binary (config kept)"
    exit "${1:-0}"
}

fetch_installer() {
    # Prints the path of a runnable install-server.sh.
    if [ -f "$SCRIPT_DIR/install-server.sh" ]; then
        printf '%s' "$SCRIPT_DIR/install-server.sh"
        return 0
    fi
    tmp=$(mktemp /tmp/artery-install-server.XXXXXX.sh)
    url="https://raw.githubusercontent.com/$REPO/main/scripts/install-server.sh"
    say "-- downloading installer: $url" >&2
    curl -fsSL --max-time 60 "$url" -o "$tmp" || die "cannot download install-server.sh"
    if command -v sha256sum >/dev/null 2>&1; then
        say "-- installer sha256: $(sha256sum "$tmp" | cut -d' ' -f1)" >&2
    fi
    printf '%s' "$tmp"
}

cmd_install() {
    need_root install
    installer=$(fetch_installer)
    # Remaining flags pass straight through (--domain/--psk/--version/...).
    sh "$installer" "$@"
    say ""
    say "Manage it with:  artery-server.sh status | doctor | logs"
    say "Client config:   artery-server.sh client-config"
}

cmd_update() {
    need_root update
    [ -f "$CFG" ] || die "no $CFG — run install first"
    domain=$(sed -n 's/.*"domain": *"\([^"]*\)".*/\1/p' "$CFG" | head -1)
    [ -n "$domain" ] || die "cannot read domain from $CFG"
    installer=$(fetch_installer)
    # Idempotent installer: matching binary is kept, config never clobbered.
    sh "$installer" --domain "$domain" "$@"
}

svc() {
    need_root "$1"
    command -v systemctl >/dev/null 2>&1 || die "systemctl not found (not a systemd host?)"
    systemctl "$1" "$UNIT"
}

cmd_status() {
    if command -v systemctl >/dev/null 2>&1; then
        systemctl --no-pager --full status "$UNIT" || true
    fi
    [ -x "$BIN" ] && say "binary: $($BIN version 2>/dev/null || echo unknown)"
    say "config: $CFG $( [ -f "$CFG" ] && echo present || echo MISSING )"
    if command -v ss >/dev/null 2>&1; then
        ss -lunp 2>/dev/null | grep -E ':53[[:space:]]' || say "port 53/udp: not listening"
    fi
}

cmd_logs() {
    lines=100
    if [ "${1:-}" = "-n" ]; then lines="${2:-100}"; fi
    exec journalctl -u "$UNIT" -n "$lines" -f
}

ok()   { say "  ok    $*"; }
warn() { say "  WARN  $*"; }
bad()  { say "  FAIL  $*"; FAILS=$((FAILS + 1)); }

cmd_doctor() {
    FAILS=0
    say "== artery doctor =="
    if [ -x "$BIN" ]; then ok "binary $BIN ($($BIN version 2>/dev/null || echo '?'))"
    else bad "binary missing: $BIN (run install)"; fi

    if [ -f "$CFG" ]; then
        ok "config $CFG"
        perms=$(stat -c %a "$CFG" 2>/dev/null || stat -f %Lp "$CFG" 2>/dev/null || echo '?')
        if [ "$perms" = 600 ]; then ok "config permissions 600"
        else warn "config permissions $perms (want 600 — it holds the PSK)"; fi
        if grep -q 'REPLACE_WITH' "$CFG"; then bad "config still has placeholder PSK"
        else ok "PSK is set (not the placeholder)"; fi
        domain=$(sed -n 's/.*"domain": *"\([^"]*\)".*/\1/p' "$CFG" | head -1)
        say "  info  domain: ${domain:-unknown}"
    else
        bad "config missing: $CFG"
        domain=""
    fi

    if command -v systemctl >/dev/null 2>&1; then
        if systemctl is-active --quiet "$UNIT"; then ok "service active"
        else bad "service not active (journalctl -u $UNIT -n 50)"; fi
        if systemctl is-enabled --quiet "$UNIT" 2>/dev/null; then ok "service enabled at boot"
        else warn "service not enabled at boot"; fi
    else
        warn "no systemctl — cannot check the service"
    fi

    if command -v ss >/dev/null 2>&1; then
        if ss -lun 2>/dev/null | grep -qE ':53[[:space:]]'; then ok "listening on 53/udp"
        else bad "nothing listening on 53/udp"; fi
    fi

    # Local answer check: a foreign query must get NXDOMAIN, proving the
    # authoritative server (not some other resolver) owns the port.
    if command -v dig >/dev/null 2>&1 && [ -n "${domain:-}" ]; then
        ans=$(dig +time=3 +tries=1 @127.0.0.1 "$domain" TXT 2>/dev/null | sed -n 's/.*status: \([A-Z]*\).*/\1/p' | head -1)
        case "$ans" in
            NXDOMAIN) ok "local query answered NXDOMAIN (server is up)" ;;
            "")       warn "local dig got no answer (firewall? not bound to 127.0.0.1?)" ;;
            *)        warn "local dig status: $ans (expected NXDOMAIN for a bare query)" ;;
        esac
        # Delegation check from the public side, when a resolver is reachable.
        ns=$(dig +time=3 +tries=1 +short NS "$domain" 2>/dev/null | head -1)
        if [ -n "$ns" ]; then ok "public NS delegation: $ns"
        else warn "no public NS record for $domain yet (add NS + A records, wait for TTL)"; fi
    else
        warn "dig not installed — skipping live DNS checks (apt-get install -y dnsutils)"
    fi

    if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
        if ufw status | grep -qE '53/(udp|tcp)'; then ok "ufw allows 53"
        else warn "ufw is active but 53/udp is not allowed (ufw allow 53/udp)"; fi
    fi

    if [ "$FAILS" -gt 0 ]; then
        say "doctor: $FAILS failure(s) — fix the FAIL lines first"
        exit 1
    fi
    say "doctor: all checks passed"
}

cmd_client_config() {
    need_root client-config
    [ -f "$CFG" ] || die "no $CFG — run install first"
    domain=$(sed -n 's/.*"domain": *"\([^"]*\)".*/\1/p' "$CFG" | head -1)
    psk=$(sed -n 's/.*"psk": *"\([^"]*\)".*/\1/p' "$CFG" | head -1)
    [ -n "$domain" ] && [ -n "$psk" ] || die "domain/psk not found in $CFG (multi-PSK config? use a psks[] key)"
    cat <<EOF
{
  "socks_listen": "127.0.0.1:1080",
  "http_listen": "127.0.0.1:8080",
  "domain": "$domain",
  "psk": "$psk",
  "resolvers": ["1.1.1.1", "8.8.8.8", "9.9.9.9", "tcp://9.9.9.9:53", "https://cloudflare-dns.com/dns-query"],
  "mode": "failover",
  "query_payload": 110,
  "down_payload": 1100,
  "pad_pow2": true,
  "pacing": true,
  "lang": "fa",
  "status_json_path": "status.json",
  "status_json_interval_ms": 1000
}
EOF
    say "# Save as client.json next to the client. Contains the PSK — share privately." >&2
}

cmd_keygen() {
    if [ -x "$BIN" ]; then
        "$BIN" keygen
    else
        die "binary not installed yet (run install, or use a client binary's keygen)"
    fi
}

cmd_uninstall() {
    need_root uninstall
    purge=0
    [ "${1:-}" = "--purge" ] && purge=1
    if command -v systemctl >/dev/null 2>&1; then
        systemctl disable --now "$UNIT" 2>/dev/null || true
    fi
    rm -f /etc/systemd/system/artery.service
    command -v systemctl >/dev/null 2>&1 && systemctl daemon-reload || true
    rm -f "$BIN"
    if [ "$purge" = 1 ]; then
        rm -rf /etc/artery
        say "uninstalled (config purged)"
    else
        say "uninstalled (config kept at $CFG — --purge deletes it)"
    fi
}

case "${1:-}" in
    install) shift; cmd_install "$@" ;;
    update) shift; cmd_update "$@" ;;
    start|stop|restart) svc "$1" ;;
    status) cmd_status ;;
    logs) shift; cmd_logs "$@" ;;
    doctor) cmd_doctor ;;
    client-config) cmd_client_config ;;
    keygen) cmd_keygen ;;
    uninstall) shift; cmd_uninstall "$@" ;;
    -h|--help|help|"") usage 0 ;;
    *) say "artery-server: unknown command: $1" >&2; usage 2 ;;
esac
