#!/usr/bin/env bash
# artery end-to-end through REAL recursive resolvers (Unbound and BIND):
#
#   curl ──► artery client ──► unbound / named ──► artery server ──► origin.py
#
# e2e.sh relays raw datagrams and therefore accepts replies that no real
# resolver would. This test is the one that proves the server is a name server
# a resolver will talk to: echoed question, AA bit, EDNS, size limits, negative
# answers, TCP. No root and no network needed; everything runs on loopback.
#
# Usage:    tests/e2e/real-resolver.sh [PATH_TO_ARTERY_BINARY]
# Requires: python3, curl, dig, openssl, and unbound and/or named
#           (Debian/Ubuntu: apt install unbound bind9 bind9-dnsutils)
set -euo pipefail

cd "$(dirname "$0")/../.."
ARTERY="$(realpath "${1:-./artery}")"
W="$(mktemp -d /tmp/artery-rr.XXXXXX)"
DOMAIN=t.example.test
PASS=0
PIDS=()

# Loopback only: a proxy configured in the environment must not see any of it.
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY NO_PROXY http_proxy https_proxy all_proxy no_proxy

cleanup() {
  for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null || true; done
  wait 2>/dev/null || true
}
trap cleanup EXIT

step() { printf '\n=== %s ===\n' "$*"; }
ok() { printf 'PASS: %s\n' "$*"; PASS=$((PASS + 1)); }
fail() {
  printf 'FAIL: %s\n' "$*" >&2
  for f in "$W"/*.log; do printf -- '--- %s\n' "$f" >&2; tail -8 "$f" >&2; done
  exit 1
}
bg() { # LOGNAME CMD...
  local log="$W/$1.log"; shift
  "$@" >"$log" 2>&1 &
  PIDS+=("$!")
}


# The checksum of what origin.py sends for /r/N.
want() { python3 -c "import hashlib,random,sys; print(hashlib.sha256(random.Random($1).randbytes($1)).hexdigest())"; }

# One client with these resolvers: a page, then 60 kB, byte for byte.
try_resolvers() { # MODE RESOLVER...
  local mode="$1" got pid; shift
  python3 - "$W" "$mode" "$@" <<'PY'
import json, sys
w, mode = sys.argv[1:3]
c = json.load(open(f"{w}/client.json"))
c.update(socks_listen="127.0.0.1:11095", http_listen="", mode=mode, resolvers=sys.argv[3:])
json.dump(c, open(f"{w}/try.json", "w"), indent=1)
PY
  "$ARTERY" client --config "$W/try.json" >"$W/try.log" 2>&1 &
  pid=$!; PIDS+=("$pid")
  got=$(curl -fsS --retry 20 --retry-connrefused --retry-delay 0 --retry-max-time 5 --max-time 20 --socks5-hostname 127.0.0.1:11095 http://127.0.0.1:18080/) || fail "$mode, $*: no answer"
  [[ "$got" == "hello from origin" ]] || fail "$mode, $*: $got"
  got=$(curl -fsS --max-time 40 --socks5-hostname 127.0.0.1:11095 http://127.0.0.1:18080/r/60000 | sha256sum | cut -d' ' -f1)
  [[ "$got" == "$(want 60000)" ]] || fail "$mode, $*: 60 kB damaged or incomplete"
  kill "$pid"; wait "$pid" 2>/dev/null || true
}

step "preflight"
[[ -x "$ARTERY" ]] || fail "no binary at $ARTERY (build with: blood build -o artery)"
"$ARTERY" version
for c in python3 curl dig openssl; do command -v "$c" >/dev/null || fail "$c required"; done
PATH="$PATH:/usr/sbin:/usr/local/sbin"
RESOLVERS=()

PSK=$("$ARTERY" keygen 2>/dev/null | sed -n 's/^psk: //p')
python3 - "$W" "$PSK" "$DOMAIN" <<'PY'
import json, sys
w, psk, domain = sys.argv[1:]
json.dump({
    "listen": "127.0.0.1:53530", "domain": domain, "psk": psk,
    "ns_host": "ns.example.test", "log_level": "info",
    "allow_private_targets": True,  # the origin listens on loopback
    "admin_listen": "127.0.0.1:19053", "control_token": "e2e-control-token-0123",
}, open(f"{w}/server.json", "w"), indent=1)
json.dump({
    "socks_listen": "127.0.0.1:11080", "http_listen": "127.0.0.1:11081",
    "domain": domain, "psk": psk,
    "resolvers": ["127.0.0.1:15301", "127.0.0.1:15302"],
    "log_level": "info",
}, open(f"{w}/client.json", "w"), indent=1)
PY

step "start origin, artery server and the resolvers"
bg origin python3 tests/e2e/origin.py 127.0.0.1 18080 18081
bg server "$ARTERY" server --config "$W/server.json"
SERVER_PID="${PIDS[-1]}"

if command -v unbound >/dev/null; then
  cat >"$W/unbound.conf" <<CONF
server:
  interface: 127.0.0.1@15301
  access-control: 127.0.0.0/8 allow
  do-daemonize: no
  do-not-query-localhost: no
  do-ip6: no
  username: ""
  chroot: ""
  directory: "$W"
  pidfile: ""
  logfile: ""
  use-syslog: no
  verbosity: 1
  log-servfail: yes
  module-config: "iterator"
  local-zone: "test." nodefault
remote-control:
  control-enable: no
stub-zone:
  name: "$DOMAIN"
  stub-addr: 127.0.0.1@53530
CONF
  # Run a copy: distribution AppArmor profiles are tied to the original path
  # and would stop the daemon from reading a config in \$W.
  cp "$(command -v unbound)" "$W/unbound"
  bg unbound "$W/unbound" -d -c "$W/unbound.conf"
  RESOLVERS+=("127.0.0.1:15301")
fi
if command -v named >/dev/null; then
  mkdir -p "$W/named.d"
  cat >"$W/named.conf" <<CONF
options {
  directory "$W/named.d";
  port 53530;                       // where authoritative servers live
  listen-on port 15302 { 127.0.0.1; };
  listen-on-v6 { none; };
  recursion yes;
  allow-query { any; };
  allow-recursion { any; };
  pid-file none;
  session-keyfile none;
  dnssec-validation no;
};
controls { };
zone "$DOMAIN" { type static-stub; server-addresses { 127.0.0.1; }; };
CONF
  cp "$(command -v named)" "$W/named"
  bg named "$W/named" -g -c "$W/named.conf"
  RESOLVERS+=("127.0.0.1:15302")
fi
[[ ${#RESOLVERS[@]} -gt 0 ]] || fail "neither unbound nor named is installed"
sleep 2

step "the server answers like a name server"
D="dig +time=3 +tries=1 @127.0.0.1 -p 53530"
$D "$DOMAIN" NS +short | grep -qx "ns.example.test." || fail "no apex NS answer"
$D "$DOMAIN" SOA +noall +answer | grep -q "SOA" || fail "no apex SOA answer"
$D "$DOMAIN" A | grep -q "status: NOERROR" || fail "the apex must be NOERROR, never NXDOMAIN"
$D "nope.$DOMAIN" TXT >"$W/nx.txt"
grep -q "status: NXDOMAIN" "$W/nx.txt" || fail "unknown name must be NXDOMAIN"
grep -q "flags: qr aa rd;" "$W/nx.txt" || fail "reply must be authoritative (aa) and not claim recursion (ra)"
grep -qE "IN[[:space:]]+SOA" "$W/nx.txt" || fail "negative answer without SOA"
$D example.org A | grep -q "status: REFUSED" || fail "names outside the zone must be REFUSED"
ok "apex NS/SOA, NXDOMAIN with SOA, AA set, REFUSED outside the zone"

step "TCP and the admin socket accept connections"
$D +tcp "nope.$DOMAIN" TXT | grep -q "status: NXDOMAIN" || fail "no answer over TCP"
python3 - <<'PY' || fail "admin socket"
import json, socket
s = socket.create_connection(("127.0.0.1", 19053), timeout=3)
s.sendall(b'{"token":"e2e-control-token-0123","op":"stats"}\n')
r = json.loads(s.makefile().readline())
assert "uptime_s" in r, r
PY
ok "DNS over TCP and the admin control socket"

for r in "${RESOLVERS[@]}"; do
  step "artery scan through $r"
  "$ARTERY" scan --domain "$DOMAIN" --psk "$PSK" --resolvers "$r" --timeout 4000 | tee "$W/scan.txt"
  grep -qE "^$r .*yes" "$W/scan.txt" || fail "the tunnel does not work through $r"
  ok "tunnel verified end to end through $r"
done

step "a scan says what is wrong with the setup"
says() { # VERDICT SCAN-OPTIONS...
  local want="$1"; shift
  "$ARTERY" check --domain "$DOMAIN" --psk "$PSK" --timeout 1500 "$@" >"$W/check.txt" 2>"$W/check.err" && fail "check succeeded: $*"
  grep -qE " $want\$" "$W/check.txt" || { cat "$W/check.txt" "$W/check.err"; fail "expected '$want' for $*"; }
}
says wrong_key --resolvers "${RESOLVERS[0]}" --psk "$("$ARTERY" keygen 2>/dev/null | sed -n 's/^psk: //p')"
says silent --resolvers 127.0.0.1:15399
says refused --resolvers 127.0.0.1:53530 --domain other.test
"$ARTERY" scan --config "$W/nothing.json" 2>"$W/check.err" && fail "a missing config file was ignored"
grep -q "cannot read" "$W/check.err" || fail "a missing config file is not named"
printf '{"domain": "%s", "psk": "%s", "resolvers": ["%s"], "window": "x"}' "$DOMAIN" "$PSK" "${RESOLVERS[0]}" >"$W/broken.json"
"$ARTERY" client --config "$W/broken.json" 2>"$W/check.err" && fail "a broken config file was ignored"
grep -q "window" "$W/check.err" || fail "the broken setting is not named"
"$ARTERY" client --resolver "${RESOLVERS[0]}" 2>"$W/check.err" && fail "an unknown option was ignored"
grep -q -- "--resolver" "$W/check.err" || fail "the unknown option is not named"
ok "wrong key, dead and refusing resolvers, broken files and options are named"

step "start the client on all resolvers"
python3 - "$W" "${RESOLVERS[@]}" <<'PY'
import json, sys
p = f"{sys.argv[1]}/client.json"
c = json.load(open(p)); c["resolvers"] = sys.argv[2:]
json.dump(c, open(p, "w"), indent=1)
PY
bg client "$ARTERY" client --config "$W/client.json"
sleep 3
SOCKS=(--socks5-hostname 127.0.0.1:11080)

step "fetch through the tunnel"
GOT=$(curl -fsS --max-time 30 "${SOCKS[@]}" http://127.0.0.1:18080/) || fail "no answer through the tunnel"
[[ "$GOT" == "hello from origin" ]] || fail "wrong body: $GOT"
ok "HTTP over SOCKS5 through a real resolver"

step "transfers in both directions, byte for byte"
GOT=$(curl -fsS --max-time 60 "${SOCKS[@]}" http://127.0.0.1:18080/r/300000 | sha256sum | cut -d' ' -f1)
[[ "$GOT" == "$(want 300000)" ]] || fail "300 kB download damaged or incomplete"
ok "300 kB download intact"
head -c 40000 /dev/urandom >"$W/up.bin"
GOT=$(curl -fsS --max-time 90 "${SOCKS[@]}" -H 'Expect:' --data-binary @"$W/up.bin" http://127.0.0.1:18080/sha) || fail "upload did not finish"
[[ "$GOT" == "$(sha256sum "$W/up.bin" | cut -d' ' -f1) 40000" ]] || fail "40 kB upload damaged: $GOT"
ok "40 kB upload intact"

step "a second client at the same time"
python3 - "$W" <<'PY'
import json, sys
c = json.load(open(f"{sys.argv[1]}/client.json"))
c["socks_listen"], c["http_listen"] = "127.0.0.1:11090", ""
json.dump(c, open(f"{sys.argv[1]}/client2.json", "w"), indent=1)
PY
bg client2 "$ARTERY" client --config "$W/client2.json"
sleep 3
for i in 1 2 3; do
  for port in 11080 11090; do
    GOT=$(curl -fsS --max-time 15 --socks5-hostname 127.0.0.1:$port http://127.0.0.1:18080/) || fail "client on port $port got no answer (round $i)"
    [[ "$GOT" == "hello from origin" ]] || fail "client on port $port: wrong body: $GOT"
  done
done
ok "two clients share the server without disturbing each other"

step "a good resolver among useless ones"
bg liar python3 tests/e2e/liar.py 127.0.0.1 15311:txt 15312:nx 15313:refused 15314:silent
for mode in failover roundrobin mirror aggregate; do
  try_resolvers "$mode" 127.0.0.1:15311 127.0.0.1:15312 127.0.0.1:15313 127.0.0.1:15314 "${RESOLVERS[0]}"
done
ok "forged answers, NXDOMAIN, REFUSED and silence do not stop the tunnel, in any mode"

step "resolvers over TCP, TLS and HTTPS"
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout "$W/ca.key" -out "$W/ca.pem" -subj "/CN=artery e2e CA" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout "$W/tls.key" -out "$W/tls.csr" -subj "/CN=localhost" 2>/dev/null
printf 'subjectAltName=IP:127.0.0.1,DNS:localhost\nbasicConstraints=CA:FALSE\n' >"$W/tls.ext"
openssl x509 -req -in "$W/tls.csr" -CA "$W/ca.pem" -CAkey "$W/ca.key" -CAcreateserial -days 2 -extfile "$W/tls.ext" -out "$W/tls.pem" 2>/dev/null
bg tls python3 tests/e2e/tls-front.py 127.0.0.1 15853 15443 127.0.0.1 "${RESOLVERS[0]##*:}" "$W/tls.pem" "$W/tls.key"
sleep 1
try_resolvers failover "tcp://${RESOLVERS[0]}"
SSL_CERT_FILE="$W/ca.pem" try_resolvers failover "tls://127.0.0.1:15853"
SSL_CERT_FILE="$W/ca.pem" try_resolvers failover "https://localhost:15443/dns-query"
[[ $(grep -c dot "$W/tls.log") -le 4 ]] || fail "DoT opens a connection per query"
[[ $(grep -c doh "$W/tls.log") -le 20 ]] || fail "DoH opens a connection per query"
ok "tcp://, tls:// and https:// resolvers, with connections reused"

step "plain HTTP through the HTTP proxy"
GOT=$(curl -fsS --max-time 15 -x http://127.0.0.1:11081 http://127.0.0.1:18080/host) || fail "HTTP proxy"
[[ "$GOT" == "127.0.0.1:18080" ]] || fail "HTTP proxy: origin saw host '$GOT'"
GOT=$(curl -fsS --max-time 15 http://127.0.0.1:11081/pac)
[[ "$GOT" == *"SOCKS5 127.0.0.1:11080"* && "$GOT" != *"; DIRECT"* ]] || fail "PAC file: $GOT"
ok "http:// requests and the PAC file"

step "targets that cannot be reached close at once"
S=$(date +%s%N)
curl -sS --max-time 20 "${SOCKS[@]}" http://127.0.0.1:18099/ >/dev/null 2>&1 && fail "a closed port answered"
curl -sS --max-time 20 "${SOCKS[@]}" http://no-such-host.invalid/ >/dev/null 2>&1 && fail "a bad name answered"
MS=$((($(date +%s%N) - S) / 1000000))
[[ $MS -lt 15000 ]] || fail "the app was left hanging for $MS ms"
ok "a refused port and an unknown name end the connection ($MS ms)"

step "the server restarts while clients are connected"
kill "$SERVER_PID"; wait "$SERVER_PID" 2>/dev/null || true
bg server2 "$ARTERY" server --config "$W/server.json"
sleep 1
for port in 11080 11090; do
  GOT=$(curl -fsS --max-time 15 --socks5-hostname 127.0.0.1:$port http://127.0.0.1:18080/) || fail "port $port: no answer after the restart"
  [[ "$GOT" == "hello from origin" ]] || fail "port $port after the restart: $GOT"
done
ok "the first request after a server restart just works"

step "private targets are closed unless allowed"
kill "${PIDS[-1]}"; wait "${PIDS[-1]}" 2>/dev/null || true
python3 - "$W" <<'PY'
import json, sys
p = f"{sys.argv[1]}/server.json"
c = json.load(open(p)); del c["allow_private_targets"]; c["log_level"] = "debug"
json.dump(c, open(p, "w"), indent=1)
PY
bg server3 "$ARTERY" server --config "$W/server.json"
sleep 1
for target in 127.0.0.1:19053 localhost:18080 169.254.169.254; do
  curl -sS --max-time 15 "${SOCKS[@]}" "http://$target/" >/dev/null 2>&1 && fail "a client reached $target on the server"
done
grep -q "blocked by the server" "$W/client.log" || fail "the client does not say why"
grep -q "169.254.169.254" "$W/server3.log" || fail "the server does not name the target at level debug"
grep -qE "no-such-host|18080" "$W/server.log" "$W/server2.log" "$W/client.log" && fail "the logs tell where people went"
ok "clients cannot reach the server's own services, and the logs tell nobody where they went"

printf '\nALL %d REAL-RESOLVER CHECKS PASSED\n' "$PASS"
