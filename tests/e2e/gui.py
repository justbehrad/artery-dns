#!/usr/bin/env python3
"""The desktop app end to end: a real engine, a real server, the real page.

    web server <- artery server <- artery client <- artery-gui <- this script

Usage: tests/e2e/gui.py [ARTERY_BINARY] [ARTERY_GUI_BINARY]

Needs python3 and curl. Two parts run only where they can, and say so:
  - the system proxy, with gsettings (into a throwaway home directory),
  - the page, with the playwright module and Chrome or Chromium.
"""

import hashlib
import http.server
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ENGINE = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else f"{ROOT}/artery")
GUI = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else f"{ROOT}/gui/desktop/target/release/artery-gui")
WORK = tempfile.mkdtemp(prefix="artery-gui-e2e.")
DATA = f"{WORK}/data"
ENV = {k: v for k, v in os.environ.items() if not k.lower().endswith("_proxy")}
ENV |= {"HOME": WORK, "ARTERY_ENGINE": ENGINE, "XDG_CURRENT_DESKTOP": "GNOME", "GSETTINGS_BACKEND": "keyfile"}
ENV.pop("XDG_CONFIG_HOME", None)
BIG = os.urandom(300_000)
passed = 0


def ok(what):
    global passed
    passed += 1
    print(f"PASS: {what}", flush=True)


def check(what, got, want=True):
    if got != want:
        sys.exit(f"FAIL: {what}\n  got  {got!r}\n  want {want!r}")
    ok(what)


def until(what, test, seconds=20):
    end = time.time() + seconds
    while time.time() < end:
        if test():
            return ok(what)
        time.sleep(0.1)
    sys.exit(f"FAIL: {what} (waited {seconds} s)")


def free_port(kind=socket.SOCK_STREAM):
    with socket.socket(socket.AF_INET, kind) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Origin(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Length", str(len(BIG)))
        self.end_headers()
        self.wfile.write(BIG)

    def log_message(self, *_):
        pass


class App:
    """artery-gui without a window, used the way its page does."""

    http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def __init__(self):
        self.process = subprocess.Popen([GUI, "--no-open", "--data-dir", DATA], stdout=subprocess.PIPE, text=True, env=ENV)
        self.address = self.process.stdout.readline().strip()
        self.base, self.code = self.address.split("/#")
        self.token = ""

    def enter(self):
        self.token = self("/api/enter", {"code": self.code})["token"]
        return self

    def __call__(self, path, body=None):
        headers = {"Content-Type": "application/json", "X-Artery": "1", "X-Artery-Token": self.token}
        data = None if body is None else json.dumps(body).encode()
        try:
            return json.load(self.http.open(urllib.request.Request(self.base + path, data, headers), timeout=10))
        except urllib.error.HTTPError as e:
            text = e.read().decode()
            return {"status": e.code, **(json.loads(text) if text else {})}

    def run(self):
        return self("/api/state")["run"]


def proxy(key=None):
    """What the desktop's proxy settings are; None without gsettings."""
    keys = [("org.gnome.system.proxy", "mode"), ("org.gnome.system.proxy.http", "host"), ("org.gnome.system.proxy.http", "port"), ("org.gnome.system.proxy", "ignore-hosts")]
    out = []
    for place, name in keys:
        r = subprocess.run(["gsettings", "get", place, name], env=ENV, capture_output=True, text=True)
        if r.returncode:
            return None
        out.append(r.stdout.strip())
    return out


def fetch(*proxy_option):
    r = subprocess.run(["curl", "-sS", "-m", "60", *proxy_option, f"http://127.0.0.1:{origin_port}/"], env=ENV, capture_output=True)
    return hashlib.sha256(r.stdout).hexdigest() if r.returncode == 0 else r.stderr.decode()


def page_test(app):
    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        return print("SKIP: the page (no playwright)")
    browser = next(filter(None, map(shutil.which, ["google-chrome", "chromium", "chromium-browser"])), None)
    if not browser:
        return print("SKIP: the page (no Chrome)")
    trouble = []
    wide = """() => [...document.querySelectorAll('body *')].filter((e) => {
        const b = e.getBoundingClientRect(), w = document.documentElement.clientWidth;
        return b.width && !e.closest('svg') && (b.right > w + 1 || b.left < -1);
    }).map((e) => e.tagName + '.' + e.className)"""
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path=browser, args=["--no-sandbox", "--no-proxy-server"])
        page = b.new_page(viewport={"width": 1120, "height": 768})
        page.on("console", lambda m: trouble.append(m.text))
        page.on("pageerror", lambda e: trouble.append(str(e)))
        page.goto(app.address)
        page.get_by_text("artery://").first.wait_for()
        page.locator("textarea").first.fill(json.dumps(client))
        page.get_by_role("button", name="Add", exact=True).click()
        page.get_by_role("button", name="Connect", exact=True).click()
        page.get_by_role("heading", name="Connected").wait_for(timeout=20_000)
        ok("the page: add a profile and connect")
        for language, heading in [("فارسی", "وصل است"), ("English", "Connected")]:
            page.locator("header .tab").nth(4).click()
            page.get_by_role("radio", name=language).click()
            for width in (1120, 820, 400):
                page.set_viewport_size({"width": width, "height": 768})
                for tab in range(5):
                    page.locator("header .tab").nth(tab).click()
                    page.wait_for_timeout(120)
                    trouble += [f"{language} {width}px tab {tab}: {e} is cut off" for e in page.evaluate(wide)[:3]]
            page.locator("header .tab").nth(0).click()
            page.get_by_role("heading", name=heading).wait_for()
        check("the page: every view in both languages and three widths, no errors", trouble, [])
        page.get_by_role("button", name="Disconnect").click()
        page.get_by_role("heading", name="Disconnected").wait_for()
        ok("the page: disconnect")
        b.close()


# ---- the other end ----

origin = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Origin)
origin_port = origin.server_port
threading.Thread(target=origin.serve_forever, daemon=True).start()

psk = re.search(r"psk: (\S+)", subprocess.run([ENGINE, "keygen"], capture_output=True, text=True).stdout).group(1)
dns = free_port(socket.SOCK_DGRAM)
server = {"listen": f"127.0.0.1:{dns}", "listen_tcp": "", "domain": "t.example.test", "psk": psk, "allow_private_targets": True}
client = {"domain": "t.example.test", "psk": psk, "resolvers": [f"127.0.0.1:{dns}"], "socks_listen": f"127.0.0.1:{free_port()}", "http_listen": f"127.0.0.1:{free_port()}"}
with open(f"{WORK}/server.json", "w") as f:
    json.dump(server, f)
os.chmod(f"{WORK}/server.json", 0o600)
far_end = subprocess.Popen([ENGINE, "server", "--config", f"{WORK}/server.json"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
app = None
want = hashlib.sha256(BIG).hexdigest()

try:
    app = App()
    check("nobody gets in without the code", app("/api/state").get("status"), 401)
    page_test(app)
    # The page used the code up, if it ran.
    if app("/api/enter", {"code": app.code}).get("status") == 401:
        app.process.terminate()
        app.process.wait(10)
        shutil.rmtree(DATA)
        app = App()
    app.enter()

    check("a broken import says what is wrong", app("/api/import", {"text": "artery://nonsense"}).get("code"), "link")
    me = app("/api/import", {"text": json.dumps(client)})["id"]
    app("/api/connect", {"id": me})
    until("connected", lambda: app.run()["phase"] == "on")
    check("a download through SOCKS5", fetch("--socks5-hostname", client["socks_listen"]), want)
    check("a download through HTTP", fetch("--proxy", client["http_listen"]), want)
    until("the traffic is counted", lambda: app.run()["status"]["totals"]["down_bytes"] >= 2 * len(BIG))
    told = json.dumps([app("/api/state"), app("/api/log?after=0")])
    check("the key is in no answer", psk.rstrip("=") in told, False)
    check("the key is in no log", psk.rstrip("=") in open(f"{DATA}/run/engine.log").read(), False)
    check("profiles and configs are private", {oct(os.stat(f"{DATA}/{f}").st_mode & 0o777) for f in ("profiles.json", "run/client.json")}, {"0o600"})

    again = subprocess.run([GUI, "--background", "--data-dir", DATA], env=ENV, timeout=20)
    check("a second copy steps back", (again.returncode, app.run()["phase"]), (0, "on"))

    app("/api/disconnect", {})
    until("disconnected", lambda: app.run()["phase"] == "off")
    check("no engine is left", os.path.exists(f"{DATA}/run/engine.pid"), False)

    before = proxy()
    if before is None:
        print("SKIP: the system proxy (no gsettings)")
    else:
        ours = ["'manual'", "'127.0.0.1'", client["http_listen"].split(":")[1]]
        app("/api/profile/save", {"id": me, "system_proxy": True})
        app("/api/connect", {"id": me})
        until("the system proxy is set once connected", lambda: proxy()[:3] == ours)
        app("/api/proxy", {"on": False})
        until("it can be switched off", lambda: proxy() == before)
        time.sleep(1)
        check("and stays off", proxy(), before)
        app("/api/proxy", {"on": True})
        until("and on again", lambda: proxy()[:3] == ours)
        engine = int(open(f"{DATA}/run/engine.pid").read())
        app.process.send_signal(signal.SIGKILL)
        app.process.wait()
        gone = lambda: not os.path.exists(f"/proc/{engine}") or ") Z " in open(f"/proc/{engine}/stat").read()
        until("killed: the engine goes with it", gone, 5)
        app = App().enter()
        until("the next start puts the old proxy settings back", lambda: proxy() == before)

    app("/api/quit", {})
    check("quit ends the program", app.process.wait(10), 0)
    print(f"\n{passed} checks passed")
finally:
    for p in (far_end, app and app.process):
        if p and p.poll() is None:
            p.kill()
    shutil.rmtree(WORK, ignore_errors=True)
