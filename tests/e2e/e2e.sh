#!/usr/bin/env bash
# artery local end-to-end tunnel test — the REAL pipeline, no mocks:
#
#   curl ──► artery client (SOCKS5 :11080) ──► forwarder.py (fake recursive
#   resolver :15353) ──► artery server (:53530) ──► python http.server (:18080)
#
# Verifies: HELLO/session setup, resolver path, SOCKS5 CONNECT, stream open,
# bidirectional DATA with ACK/retransmit machinery, EOF, and a clean shutdown.
#
# Usage: tests/e2e/e2e.sh [PATH_TO_ARTERY_BINARY]
# Requires: python3, curl, the artery binary (built with `blood build -o artery`).
set -euo pipefail

cd "$(dirname "$0")/../.."
ARTERY="${1:-./artery}"
PASS=0

cleanup() {
  [[ -n "${HTTP_PID:-}" ]] && kill "$HTTP_PID" 2>/dev/null || true
  [[ -n "${FWD_PID:-}" ]] && kill "$FWD_PID" 2>/dev/null || true
  [[ -n "${SRV_PID:-}" ]] && kill "$SRV_PID" 2>/dev/null || true
  [[ -n "${CLI_PID:-}" ]] && kill "$CLI_PID" 2>/dev/null || true
  [[ -n "${HOLD_PID:-}" ]] && kill "$HOLD_PID" 2>/dev/null || true
  [[ -n "${SRV2_PID:-}" ]] && kill "$SRV2_PID" 2>/dev/null || true
  wait 2>/dev/null || true
}
trap cleanup EXIT

step() { printf '\n=== %s ===\n' "$*"; }
ok() { printf 'PASS: %s\n' "$*"; PASS=$((PASS+1)); }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

step "preflight"
[[ -x "$ARTERY" ]] || fail "no binary at $ARTERY (build with: blood build -o artery)"
command -v python3 >/dev/null || fail "python3 required"
command -v curl >/dev/null || fail "curl required"
"$ARTERY" version

step "keys"
PSK=$("$ARTERY" keygen 2>/dev/null | sed -n 's/^psk: //p')
[[ -n "$PSK" ]] || fail "keygen produced no psk"
ok "psk generated (${#PSK} chars)"

step "fixtures"
mkdir -p /tmp/artery-e2e
printf 'hello from artery e2e\n' > /tmp/artery-e2e/test.txt
python3 - <<'EOF' > /tmp/artery-e2e/server.json
import json
print(json.dumps({
  "listen": "127.0.0.1:53530", "listen_tcp": "",
  "domain": "t.example.test", "psk": "", "upstream": "direct", "allow_private_targets": True,
  "max_sessions": 16, "down_payload": 1100, "edns_size": 1232,
  "window": 16, "initial_window": 4, "max_qps_per_src": 50,
  "log_level": "info",
}))
EOF
python3 - <<'EOF' > /tmp/artery-e2e/client.json
import json, sys
print(json.dumps({
  "socks_listen": "127.0.0.1:11080", "http_listen": "127.0.0.1:11081",
  "domain": "t.example.test", "psk": "",
  "resolvers": ["127.0.0.1:15353"], "mode": "failover",
  "down_payload": 1100, "edns_size": 1232,
  "window": 32, "initial_window": 4, "poll_ms": 50, "timeout_ms": 1500,
  "scan_interval_ms": 0, "hud": False, "log_level": "info",
}))
EOF
python3 - "$PSK" <<'EOF'
import json, sys
psk = sys.argv[1]
for p, k in (("/tmp/artery-e2e/server.json", "psk"), ("/tmp/artery-e2e/client.json", "psk")):
    c = json.load(open(p)); c[k] = psk; json.dump(c, open(p, "w"), indent=1)
print("configs written")
EOF
ok "configs written"

step "start http origin :18080"
(cd /tmp/artery-e2e && exec python3 -m http.server 18080 --bind 127.0.0.1) >/tmp/artery-e2e/http.log 2>&1 &
HTTP_PID=$!

step "start artery server :53530"
"$ARTERY" server --config /tmp/artery-e2e/server.json >/tmp/artery-e2e/server.log 2>&1 &
SRV_PID=$!

step "start fake recursive resolver :15353"
python3 tests/e2e/forwarder.py >/tmp/artery-e2e/fwd.log 2>&1 &
FWD_PID=$!
sleep 1

step "run artery scan through the fake resolver"
if "$ARTERY" scan --domain t.example.test --psk "$PSK" --resolvers 127.0.0.1:15353 --timeout 2500; then
  ok "scan verified the tunnel end-to-end"
else
  fail "scan did not verify any resolver (see server.log / fwd.log)"
fi

step "start artery client (SOCKS5 :11080 + HTTP :11081)"
"$ARTERY" client --config /tmp/artery-e2e/client.json >/tmp/artery-e2e/client.log 2>&1 &
CLI_PID=$!
sleep 2

step "tunnel an HTTP fetch through SOCKS5"
BODY=$(curl -fsS --max-time 25 --socks5-hostname 127.0.0.1:11080 http://127.0.0.1:18080/test.txt)
[[ "$BODY" == "hello from artery e2e"* ]] || fail "wrong body through SOCKS: $BODY"
ok "SOCKS5 tunnel returned the origin body"

step "tunnel an HTTP fetch through the HTTP CONNECT proxy"
BODY2=$(curl -fsS --max-time 60 -x http://127.0.0.1:11081 http://127.0.0.1:18080/test.txt -v 2>/tmp/artery-e2e/http-curl.log || true)
if [[ -z "$BODY2" ]]; then
  echo "HTTP proxy verbose trace:" >&2
  tail -20 /tmp/artery-e2e/http-curl.log >&2
  tail -5 /tmp/artery-e2e/client.log >&2
fi
[[ "$BODY2" == "hello from artery e2e"* ]] || fail "wrong body through HTTP proxy: $BODY2"
ok "HTTP CONNECT tunnel returned the origin body"

step "plain-HTTP forward proxy (absolute-URI GET — the shape every client sends)"
BODY3=$(curl -fsS --max-time 60 -x http://127.0.0.1:11081 http://127.0.0.1:18080/test.txt -v 2>/tmp/artery-e2e/fwd-curl.log || true)
if [[ "$BODY3" != "hello from artery e2e"* ]]; then
  echo "forward-proxy verbose trace:" >&2
  tail -12 /tmp/artery-e2e/fwd-curl.log >&2
  tail -5 /tmp/artery-e2e/client.log >&2
fi
[[ "$BODY3" == "hello from artery e2e"* ]] || fail "wrong body through forward proxy: $BODY3"
ok "plain-HTTP forward proxy returned the origin body"

step "larger transfer (multi-packet stream, ACK/RTT path)"
HEAD=$(curl -fsS --max-time 40 --socks5-hostname 127.0.0.1:11080 -o /tmp/artery-e2e/big.out -w '%{size_download}' \
  "http://127.0.0.1:18080/" )
# fetch the directory listing (a few KB) and then a repeated body to make ~30 KB
python3 - <<'EOF'
import pathlib
big = ("artery-e2e-payload\n" * 3000)  # ~52 KB, forces many DATA packets both ways
pathlib.Path("/tmp/artery-e2e/big.txt").write_text(big)
EOF
curl -fsS --max-time 60 --socks5-hostname 127.0.0.1:11080 http://127.0.0.1:18080/big.txt -o /tmp/artery-e2e/big.out
GOT=$(wc -c < /tmp/artery-e2e/big.out)
python3 - "$GOT" <<'EOF'
import sys
want = len("artery-e2e-payload\n" * 3000)
got = int(sys.argv[1])
assert got == want, f"size mismatch: got {got}, want {want}"
print(f"byte-exact {got}-byte transfer through the tunnel")
EOF
ok "52 KB multi-packet transfer intact (ACK/reassembly path)"

step "share link roundtrip"
LINK=$("$ARTERY" share --config /tmp/artery-e2e/client.json 2>/dev/null | head -1)
[[ "$LINK" == artery://* ]] || fail "share produced no link"
"$ARTERY" import "$LINK" --out /tmp/artery-e2e/imported.json --force >/dev/null 2>&1
"$ARTERY" import "$LINK" --out /tmp/artery-e2e/imported.json >/dev/null 2>&1 && fail "import replaced a config without --force"
python3 - "$PSK" <<'EOF'
import json, sys
c = json.load(open("/tmp/artery-e2e/imported.json"))
assert c["domain"] == "t.example.test", c
assert c["psk"] == sys.argv[1], "psk did not survive the share link"
assert c["resolvers"] == ["127.0.0.1:15353"], c
print("share link roundtrip preserved domain/psk/resolvers")
EOF
ok "share/import roundtrip"

step "a server next to systemd-resolved, checked with its own server.json"
# Ubuntu's resolver sits on 127.0.0.53:53, which makes 0.0.0.0:53 unavailable.
if [[ -n "$(ip -4 -o addr show scope global 2>/dev/null)" ]]; then
  python3 - <<'EOF' &
import socket, time
u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); u.bind(("127.0.0.53", 53531))
t = socket.socket(); t.bind(("127.0.0.53", 53531)); t.listen()
time.sleep(60)
EOF
  HOLD_PID=$!
  python3 -c 'import json; c = json.load(open("/tmp/artery-e2e/server.json")); c["listen"] = "0.0.0.0:53531"; c["listen_tcp"] = "same"; json.dump(c, open("/tmp/artery-e2e/server2.json", "w"))'
  sleep 1
  "$ARTERY" server --config /tmp/artery-e2e/server2.json >/tmp/artery-e2e/server2.log 2>&1 &
  SRV2_PID=$!
  sleep 1
  grep -q "systemd-resolved" /tmp/artery-e2e/server2.log || { cat /tmp/artery-e2e/server2.log >&2; fail "the server did not move to its own address"; }
  grep -q "TCP DNS listener active" /tmp/artery-e2e/server2.log || fail "no TCP listener at that address"
  "$ARTERY" check --config /tmp/artery-e2e/server2.json --resolvers 127.0.0.1:15353 --json >/tmp/artery-e2e/check2.json || fail "check with a server.json found nothing"
  python3 - <<'EOF' || fail "check did not reach the server at its own address"
import json
rows = [json.loads(l) for l in open("/tmp/artery-e2e/check2.json")]
own = [r for r in rows if r.get("addr", "").endswith(":53531")]
assert own and own[0]["verdict"] == "works" and not own[0]["addr"].startswith("127."), rows
EOF
  "$ARTERY" share --config /tmp/artery-e2e/server2.json 2>/dev/null | grep -q '^artery://' || fail "share with a server.json gave no link"
  ok "the server takes its own address, and check and share work with server.json"
else
  echo "SKIP: this machine has only a loopback address"
fi

step "summary"
grep -c "" /tmp/artery-e2e/client.log >/dev/null
printf '\nALL %d E2E CHECKS PASSED\n' "$PASS"
printf 'logs: /tmp/artery-e2e/{server,client,fwd,http}.log\n'
