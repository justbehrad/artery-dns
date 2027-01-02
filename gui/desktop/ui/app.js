import { words } from "./text.js";
import { icon } from "./icons.js";

// ---- the program behind this page ----

const store = {
  get: (k) => { try { return sessionStorage.getItem(k); } catch { return null; } },
  set: (k, v) => { try { sessionStorage.setItem(k, v); } catch { /* lasts until a reload then */ } },
};
let token = store.get("token") || "";
let state = null;
let misses = 0;
let replaced = false;

/** Asks the program. Problems come back as {code, detail}. */
async function call(path, body) {
  const options = { headers: { "X-Artery-Token": token } };
  if (body) {
    options.method = "POST";
    options.headers["Content-Type"] = "application/json";
    options.headers["X-Artery"] = "1";
    options.body = JSON.stringify(body);
  }
  const r = await fetch(path, options);
  if (r.status === 410) {
    // Artery was opened again: that window takes over and this one goes.
    replaced = true;
    window.close();
  }
  const v = await r.json().catch(() => null);
  if (r.status === 400 && v) throw v;
  if (!r.ok) throw { code: "other", detail: `HTTP ${r.status}` };
  return v;
}

/** Does something and shows the result, or says why not. */
async function act(path, body = {}) {
  try {
    const v = await call(path, body);
    await refresh();
    return v;
  } catch (e) {
    say(problem(e), true);
    return null;
  }
}

async function refresh() {
  try {
    state = await call("/api/state");
    misses = 0;
  } catch {
    misses += 1;
    if (misses < 3 && state && !replaced) return;
    state = null;
  }
  track();
  show();
}

async function poll() {
  await refresh();
  if (state && view === "activity") await readLog();
  if (!replaced) setTimeout(poll, document.hidden ? 5000 : 1000);
}

// ---- words and numbers ----

const lang = () => state?.settings.lang || store.get("lang") || (navigator.languages.some((l) => l.startsWith("fa")) ? "fa" : "en");

function t(key, fill = {}) {
  const text = words[lang()][key] ?? words.en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name) => fill[name] ?? "");
}

const num = (n, digits = 0) => new Intl.NumberFormat(lang(), { maximumFractionDigits: digits }).format(n);

function problem(e) {
  const key = `err.${e?.code}`;
  return key in words.en ? t(key, { x: e.detail }) : t("err.other", { x: e?.detail || e?.message || e });
}

function size(bytes) {
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  while (bytes >= 1000 && i < 3) { bytes /= 1000; i += 1; }
  return [num(bytes, bytes < 100 && i > 0 ? 1 : 0), units[i]];
}

function clock(ms) {
  const s = Math.floor(ms / 1000);
  return [s / 3600, (s / 60) % 60, s % 60].map((n) => String(Math.floor(n)).padStart(2, "0")).join(":");
}

// ---- building the page ----

function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "value" || k === "checked" || k === "disabled") e[k] = v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...kids.flat(3).filter((k) => k != null && k !== false));
  return e;
}

/** Names, numbers and addresses that keep their direction in Persian text. */
const ltr = (text, cls = "") => h("bdi", { dir: "ltr", class: cls }, text);

let parts = [];

/** A piece of the page that is drawn again when what `pick` returns changes. */
function live(pick, draw) {
  const box = h("div", { class: "live" });
  let last;
  const update = () => {
    const now = JSON.stringify(pick()) ?? "";
    if (now === last) return;
    last = now;
    const focus = box.contains(document.activeElement) && document.activeElement.dataset.k;
    box.replaceChildren(...[draw()].flat(3).filter(Boolean));
    if (focus) box.querySelector(`[data-k="${focus}"]`)?.focus();
  };
  update();
  parts.push(update);
  return box;
}

function button(text, onclick, { look = "", sign, key, off } = {}) {
  return h("button", { type: "button", class: look, onclick, "data-k": key || text, disabled: off }, sign && icon(sign), text && h("span", {}, text));
}

/** A button that is only a sign; `name` is for screen readers and the tooltip. */
const signButton = (sign, name, onclick, key) => h("button", { type: "button", class: "sign", onclick, title: name, "aria-label": name, "data-k": key || name }, icon(sign));

function toggle(on, onchange, name, off) {
  return h("input", { type: "checkbox", role: "switch", class: "switch", checked: on, disabled: off, "aria-label": name, "data-k": name, onchange: (e) => onchange(e.target.checked) });
}

function choice(options, chosen, pick, name) {
  return h("div", { class: "choice", role: "radiogroup", "aria-label": name }, options.map(([value, text]) =>
    h("button", { type: "button", role: "radio", "aria-checked": String(value === chosen), "data-k": `${name}-${value}`, onclick: () => value !== chosen && pick(value) }, text)));
}

let toastTimer;
function say(text, bad) {
  const box = document.getElementById("toast");
  box.textContent = text;
  box.className = bad ? "show bad" : "show";
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { box.className = ""; }, bad ? 9000 : 2500);
}

async function copy(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const box = h("textarea", { value: text });
    document.body.append(box);
    box.select();
    document.execCommand("copy");
    box.remove();
  }
  say(t("copied"));
}

/** A dialog; `make(close)` returns its content. */
function dialog(title, make) {
  const box = h("dialog", { "aria-label": title });
  const close = () => box.close();
  box.append(h("div", { class: "dialog-head" }, h("h2", {}, title), signButton("close", t("close"), close)), ...[make(close)].flat());
  box.addEventListener("close", () => box.remove());
  document.body.append(box);
  box.showModal();
  return box;
}

function field(name, input, hint) {
  return h("label", { class: "field" }, h("span", {}, name), input, hint && h("small", {}, hint));
}

// ---- what is going on ----

const active = () => state.profiles.find((p) => p.id === state.active);
const isOurs = (p) => p?.engine === "artery";
const running = () => state.run.phase !== "off";

/** The status rows of the running engine, by canonical address. */
let best = null;
let asked = {};
let diagnosed = 0;

function track() {
  const run = state?.run;
  const rows = run?.status?.resolvers;
  if (!rows) { best = null; asked = {}; } else {
    // The one that got the most queries since the last look carries the tunnel.
    const more = rows.map((r) => [r.queries - (asked[r.addr] ?? 0), r]).filter(([n, r]) => n > 0 && r.tunnel_ok);
    more.sort((a, b) => b[0] - a[0]);
    best = more.length ? more[0][1] : rows.find((r) => r.addr === best?.addr && r.tunnel_ok) ?? null;
    asked = Object.fromEntries(rows.map((r) => [r.addr, r.queries]));
  }
  // No connection after a while: find out why.
  if (run?.phase === "starting" && run.for_ms > 12000 && diagnosed !== run.started_ms && isOurs(active()) && run.profile === state.active) {
    diagnosed = run.started_ms;
    call("/api/check", { id: run.profile }).catch(() => {});
  }
}

/** The one spelling of a resolver that the engine's scans use. */
function canonical(r) {
  const at = (s, port) => (/^(\[.*\]|[^:]*)$/.test(s) ? `${s}:${port}` : /^[^[]*:.*:/.test(s) ? `[${s}]:${port}` : s);
  if (r.startsWith("https://")) {
    const [host, ...path] = r.slice(8).split("/");
    return `https://${at(host.toLowerCase(), 443)}/${path.join("/") || "dns-query"}`;
  }
  if (r.startsWith("tls://")) return `tls://${at(r.slice(6).toLowerCase(), 853)}`;
  if (r.startsWith("tcp://")) return `tcp://${at(r.slice(6), 53)}`;
  return at(r.replace("udp://", ""), 53);
}

const known = {
  "1.1.1.1": "Cloudflare", "1.0.0.1": "Cloudflare", "cloudflare-dns.com": "Cloudflare", "one.one.one.one": "Cloudflare",
  "8.8.8.8": "Google", "8.8.4.4": "Google", "dns.google": "Google",
  "9.9.9.9": "Quad9", "149.112.112.112": "Quad9", "dns.quad9.net": "Quad9",
  "208.67.222.222": "OpenDNS", "208.67.220.220": "OpenDNS", "dns.opendns.com": "OpenDNS",
  "94.140.14.14": "AdGuard", "94.140.15.15": "AdGuard", "dns.adguard-dns.com": "AdGuard",
  "178.22.122.100": "Shecan", "185.51.200.2": "Shecan",
};
const hostOf = (r) => canonical(r).replace(/^\w+:\/\//, "").split("/")[0].replace(/:\d+$/, "").replace(/^\[|\]$/g, "");
const nameOf = (r) => known[hostOf(r)];
const transports = { udp: "UDP", tcp: "TCP", tls: "DoT", https: "DoH" };
const transportOf = (r, now) => transports[now] || (/^(\w+):\/\//.exec(r) ? transports[/^(\w+)/.exec(r)[1]] : "UDP");

// ---- the frame ----

let view = "home";
let drawn = "";
const views = { home, resolvers, rules, activity, settings };

function go(name) {
  view = name;
  show();
  document.getElementById("view").scrollTo?.(0, 0);
  scrollTo(0, 0);
}

/** Draws the view if it changed, else only the parts that did. */
function show() {
  const fa = lang() === "fa";
  document.documentElement.lang = lang();
  document.documentElement.dir = t("dir");
  document.documentElement.classList.toggle("still", state ? !state.settings.motion : false);
  if (state) store.set("lang", state.settings.lang);
  const now = !state ? "gone" : !state.profiles.length && view !== "settings" ? "hello" : view;
  const key = `${now} ${fa} ${state?.active} ${state?.profiles.length}`;
  document.title = state && running() ? `${t(`phase.${state.run.phase}`)} · Artery` : "Artery";
  if (key === drawn) {
    for (const update of parts) update();
    return;
  }
  drawn = key;
  parts = [];
  const make = { gone, hello }[now] || views[now];
  document.getElementById("top").replaceChildren(...top(now));
  document.getElementById("view").replaceChildren(...[make()].flat());
  document.getElementById("view").className = now;
}

function top(now) {
  const mark = h("img", { src: "/icon.svg", alt: "", width: 40, height: 40 });
  const brand = h("button", { type: "button", class: "brand", onclick: () => go("home") }, mark, h("span", {}, "Artery"));
  if (now === "gone") return [brand];
  const tab = ([name, sign]) => h("button", { type: "button", class: "tab", "aria-current": now === name ? "page" : null, onclick: () => go(name) }, icon(sign), h("span", {}, t(`nav.${name}`)));
  const tabs = now === "hello" ? [] : [["home", "home"], ["resolvers", "globe"], ["rules", "rules"], ["activity", "activity"]];
  return [brand, h("nav", {}, tabs.map(tab)), live(() => [state.active, state.profiles.map((p) => [p.id, p.name])], switcher), signTab(now)];
}

const signTab = (now) => h("button", { type: "button", class: "tab only-sign", title: t("nav.settings"), "aria-label": t("nav.settings"), "aria-current": now === "settings" ? "page" : null, onclick: () => go("settings") }, icon("gear"));

function switcher() {
  if (state.profiles.length < 2) return null;
  const pick = (e) => (running() ? act("/api/connect", { id: e.target.value }) : act("/api/settings", { profile: e.target.value }));
  return h("select", { "aria-label": t("home.profile"), "data-k": "profile", onchange: pick }, state.profiles.map((p) => h("option", { value: p.id, selected: p.id === state.active }, p.name)));
}

const notice = () => live(() => [state.run.outdated, state.run.restarts, state.has_engine], () => [
  !state.has_engine && h("p", { class: "notice bad" }, icon("warn"), t("no_engine")),
  state.run.outdated && h("p", { class: "notice" }, t("home.outdated"), button(t("home.reconnect"), () => act("/api/connect", { id: state.active }), { look: "small" })),
  state.run.restarts > 0 && h("p", { class: "notice" }, icon("warn"), t("home.restarted", { n: num(state.run.restarts) })),
]);

function gone() {
  if (replaced) return h("div", { class: "center" }, h("h1", {}, t("gone.moved")), h("p", {}, t("gone.moved.text")));
  return h("div", { class: "center" }, h("h1", {}, t("gone.title")), h("p", {}, t("gone.text")));
}

const heading = (name, caption, ...actions) => h("div", { class: "heading" }, h("div", {}, h("h1", {}, name), h("p", {}, caption)), h("div", { class: "actions" }, actions));

// ---- dashboard ----

function home() {
  return [notice(), h("section", { class: "hero" }, h("div", { class: "hero-text" }, live(statusSlice, drawStatus)), heart()), h("section", { class: "cards" }, traffic(), bestCard(), useCard())];
}

function statusSlice() {
  const { run, scan } = state;
  const why = scan?.kind === "check" && scan.profile === run.profile && diagnosed === run.started_ms ? [scan.running, scan.of, scan.verdict, scan.failure] : null;
  return [run.phase, run.failure, run.phase === "lost" && run.status?.silent_s, run.phase === "on" && Math.floor(run.for_ms / 1000), why, active()?.name, state.has_engine];
}

function drawStatus() {
  const { run, scan } = state;
  const [, , , , why] = statusSlice();
  const line = () => {
    if (run.phase === "on") return h("p", { class: "timer" }, icon("clock"), ltr(clock(run.for_ms)));
    if (run.phase === "lost") return h("p", {}, t("home.lost", { n: num(run.status?.silent_s ?? 0) }));
    if (run.phase === "off") return h("p", run.failure ? { class: "bad" } : {}, run.failure ? problem(run.failure) : t("home.off"));
    if (why && !why[0] && (why[2] || why[3])) return h("p", { class: why[2] === "works" ? "" : "bad" }, why[2] ? t(`why.${why[2]}`) : problem(why[3]));
    return h("p", {}, why?.[0] ? t("act.checking", { n: num(scan.of || active().resolvers.length) }) : t("home.starting"));
  };
  const off = run.phase === "off";
  return [
    h("div", { class: "label" }, h("i", { class: `dot ${run.phase}` }), t("home.status"), state.profiles.length > 1 && h("span", { class: "muted" }, active()?.name)),
    h("h1", {}, t(`phase.${run.phase}`)),
    line(),
    button(t(off ? "home.connect" : run.phase === "starting" ? "home.cancel" : "home.disconnect"), () => act(off ? "/api/connect" : "/api/disconnect", { id: state.active }), { look: off ? "main" : "main on", sign: "power", key: "main", off: !state.has_engine && isOurs(active()) }),
  ];
}

// The vessels of the picture, for the pulse that runs along them.
const vessels = [
  "783,242 780,255 773,269 777,282 791,299 799,318 800,334 807,355 811,375 809,388 806,400",
  "773,268 744,281 724,286 697,284 677,276 659,267 638,261 608,270 580,275 548,278 510,276",
  "783,242 809,250 831,266 851,277 868,289 890,292 919,283 955,272 990,266",
];

function heart() {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "489 102 537 358");
  for (const points of vessels) {
    const line = document.createElementNS(ns, "polyline");
    line.setAttribute("points", points);
    line.setAttribute("pathLength", "100");
    svg.append(line);
  }
  const box = h("div", { class: "heart", "aria-hidden": "true" }, h("img", { src: "/heart.webp", alt: "" }), svg);
  const update = () => { box.dataset.phase = state?.run.phase ?? "off"; };
  update();
  parts.push(update);
  return box;
}

let range = 60;

function traffic() {
  const status = () => state.run.status;
  const rate = (name, sign, key) => live(() => size(status()?.rates?.[key] ?? 0), () => {
    const [n, unit] = size(status()?.rates?.[key] ?? 0);
    return h("div", { class: `rate ${name}` }, h("span", {}, icon(sign), t(`traffic.${name}`)), h("b", {}, ltr(n), " ", h("small", {}, ltr(`${unit}/s`))));
  });
  const total = () => {
    const s = status()?.totals;
    if (!s || !(s.up_bytes + s.down_bytes)) return t("traffic.none");
    return t("traffic.total", { down: size(s.down_bytes).join(" "), up: size(s.up_bytes).join(" ") });
  };
  const head = live(() => range, () => h("div", { class: "card-head" }, h("h2", {}, t("traffic")), choice([[60, t("traffic.range", { n: num(60) })], [120, t("traffic.range", { n: num(120) })]], range, (n) => { range = n; show(); }, t("traffic"))));
  return h("article", { class: "card traffic" }, head, h("div", { class: "rates" }, rate("down", "down", "down_bps"), rate("up", "up", "up_bps")),
    live(() => [range, status()?.samples], () => chart((status()?.samples ?? []).slice(-range))), live(total, () => h("p", { class: "muted" }, total())));
}

function chart(samples) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 600 90");
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("class", "chart");
  svg.setAttribute("aria-hidden", "true");
  const most = Math.max(1000, ...samples.map((s) => Math.max(s.down_bps, s.up_bps)));
  const first = range - samples.length;
  const line = (key) => samples.map((s, i) => `${(((first + i) * 600) / (range - 1)).toFixed(1)},${(87 - (s[key] / most) * 82).toFixed(1)}`);
  const add = (tag, cls, attr, value) => {
    const e = document.createElementNS(ns, tag);
    e.setAttribute("class", cls);
    e.setAttribute(attr, value);
    svg.append(e);
  };
  if (samples.length > 1) {
    const down = line("down_bps");
    add("polygon", "area", "points", `${down[0].split(",")[0]},90 ${down.join(" ")} 600,90`);
    add("polyline", "up", "points", line("up_bps").join(" "));
    add("polyline", "down", "points", down.join(" "));
  }
  return svg;
}

function bestCard() {
  const slow = (r) => Math.round(r.rtt_ms / 5);
  return live(() => [best && [best.addr, slow(best), best.transport], active()?.mode, state.run.status?.resolvers?.map((r) => r.tunnel_ok && r.alive && [r.addr, slow(r)])], () => {
    const rows = state.run.status?.resolvers ?? [];
    const next = best ? rows.filter((r) => r.tunnel_ok && r.alive && r !== best && r.addr !== best.addr).sort((a, b) => a.rtt_ms - b.rtt_ms).slice(0, 2) : [];
    const fact = (name, value) => h("div", {}, h("span", { class: "muted" }, name), h("b", {}, value));
    return h("article", { class: "card best" },
      h("div", { class: "card-head" }, h("h2", {}, t("best")), signButton("chevron", t("nav.resolvers"), () => go("resolvers"))),
      h("div", { class: "who" }, h("i", { class: "badge" }, icon("globe")),
        best ? h("div", {}, h("b", {}, nameOf(best.addr) ?? ltr(hostOf(best.addr))), nameOf(best.addr) && ltr(hostOf(best.addr), "mono")) : h("div", { class: "muted" }, t("best.none")),
        best?.rtt_ms > 0 && h("span", { class: "rtt" }, ltr(`${num(best.rtt_ms)} ms`))),
      next.length > 0 && h("ul", { class: "next", "aria-label": t("best.next") }, next.map((r) => h("li", {}, h("i", { class: "dot good" }), h("span", {}, nameOf(r.addr) ?? ltr(r.addr.replace(/:53$/, ""))), h("span", { class: "rtt" }, r.rtt_ms > 0 && ltr(`${num(r.rtt_ms)} ms`))))),
      h("div", { class: "facts" }, fact(t("best.strategy"), t(`mode.${active()?.mode}`)), fact(t("best.protocol"), best ? ltr(transportOf(best.addr, best.transport)) : "–"),
        rows.length > 0 && h("p", { class: "muted" }, t("best.works", { n: num(rows.filter((r) => r.tunnel_ok && r.alive).length), of: num(rows.length) }))));
  });
}

function useCard() {
  return live(() => [active()?.socks_port, active()?.http_port, active()?.system_proxy, state.run.proxied, state.run.phase, state.can_proxy], () => {
    const p = active();
    const row = (name, port) => port > 0 && h("div", { class: "address" }, h("span", { class: "muted" }, ltr(name)), ltr(`127.0.0.1:${port}`, "mono"), signButton("copy", `${t("copy")} ${name}`, () => copy(`127.0.0.1:${port}`)));
    const flip = async (on) => {
      if (await act("/api/profile/save", { id: p.id, system_proxy: on }) && running()) await act("/api/proxy", { on: on && state.run.phase !== "starting" });
    };
    const why = !p.http_port ? "use.system.http" : state.run.proxied ? "use.system.on" : p.system_proxy && running() ? "use.system.wait" : "use.system.off";
    return h("article", { class: "card use" }, h("div", { class: "card-head" }, h("h2", {}, t("use"))),
      state.can_proxy && isOurs(p) && h("label", { class: "line" }, h("span", {}, h("b", {}, t("use.system")), h("small", {}, t(why))), toggle(p.system_proxy, flip, t("use.system"), !p.http_port)),
      row("SOCKS5", p.socks_port), isOurs(p) && row("HTTP", p.http_port), h("p", { class: "muted" }, t("use.hint")));
  });
}

// ---- resolvers ----

const scanOf = (p) => (state.scan?.profile === p.id ? state.scan : null);

function resolvers() {
  const p = active();
  const save = (list) => act("/api/profile/save", { id: p.id, resolvers: list });
  const busy = () => scanOf(active())?.running;
  const actions = live(() => [busy(), isOurs(active())], () => isOurs(active()) && (busy()
    ? button(t("res.stop"), () => act("/api/scan/stop"), { sign: "close", key: "scan" })
    : [button(t("res.test"), () => act("/api/check", { id: p.id }), { sign: "check", key: "scan" }), button(t("res.find"), () => act("/api/scan", { id: p.id, builtin: true }), { sign: "search", look: "accent" })]));
  const box = h("input", { id: "new-resolver", dir: "ltr", placeholder: t("res.add.hint"), "aria-label": t("res.add") });
  const add = async (e) => {
    e.preventDefault();
    const list = box.value.split(/[\s,;]+/).filter(Boolean);
    if (list.length && await save([...active().resolvers, ...list])) box.value = "";
  };
  return [notice(), heading(t("nav.resolvers"), t("res.caption"), actions),
    live(() => scanSlice(), drawScan),
    live(() => active().mode, () => h("section", { class: "card" }, h("h2", {}, t("res.strategy")),
      choice(["failover", "roundrobin", "mirror", "aggregate"].map((m) => [m, t(`mode.${m}`)]), active().mode, (mode) => act("/api/profile/save", { id: p.id, mode }), t("res.strategy")),
      h("p", { class: "muted" }, t(`mode.${active().mode}.why`)))),
    h("form", { class: "add", onsubmit: add }, box, h("button", { type: "submit" }, icon("plus"), h("span", {}, t("res.add")))),
    live(() => [active().resolvers, rowFacts()], () => active().resolvers.length
      ? h("ul", { class: "rows" }, rowFacts().map((f) => resolverRow(f, () => save(active().resolvers.filter((r) => r !== f.entry)))))
      : h("p", { class: "muted" }, t("res.none")))];
}

/** What is known about each resolver of the active profile. */
function rowFacts() {
  const p = active();
  const now = new Map((state.run.profile === p.id && state.run.status?.resolvers || []).map((r) => [canonical(r.addr), r]));
  const tested = new Map((scanOf(p)?.rows ?? []).map((r) => [r.addr, r]));
  return p.resolvers.map((entry) => {
    const key = canonical(entry);
    const r = now.get(key);
    const s = tested.get(key) ?? tested.get(`tcp://${key}`);
    const fact = { entry, rtt: r?.rtt_ms || s?.rtt_ms || 0, transport: transportOf(entry, r?.transport) };
    if (s && !(r?.tunnel_ok)) return { ...fact, look: s.tunnel_ok ? "good" : "bad", text: t(`verdict.${s.verdict}`) };
    if (!r) return { ...fact, look: "", text: t("res.untested") };
    const share = r.queries > 20 ? ` · ${t("res.answers", { n: num(Math.min(100, (100 * r.answers) / r.queries)) })}` : "";
    if (r.tunnel_ok) return { ...fact, look: r.alive ? "good" : "slow", text: t(r.alive ? "res.works" : "res.rest") + share };
    return { ...fact, look: r.alive ? "" : "bad", text: t(r.alive ? "res.unused" : "res.rest") };
  });
}

function resolverRow(f, remove) {
  const name = nameOf(f.entry);
  return h("li", {}, h("i", { class: `dot ${f.look}` }), h("div", { class: "who-text" }, h("b", {}, name ?? ltr(f.entry)), name && ltr(f.entry, "mono")),
    h("span", { class: "tag" }, ltr(f.transport)), h("span", { class: "state" }, f.text), h("span", { class: "rtt" }, f.rtt > 0 && ltr(`${num(f.rtt)} ms`)), signButton("trash", t("res.remove", { name: f.entry }), remove));
}

function scanSlice() {
  const s = scanOf(active());
  return s?.kind === "scan" ? s : s && !s.running && s.usable === 0 ? [s.verdict, s.failure] : null;
}

function drawScan() {
  const s = scanOf(active());
  if (!scanSlice()) return null;
  if (s.failure) return h("p", { class: "notice bad" }, icon("warn"), problem(s.failure));
  const why = !s.running && s.usable === 0 && s.verdict && h("p", {}, t(`why.${s.verdict}`));
  if (s.kind === "check") return h("section", { class: "card" }, why);
  const good = s.rows.slice(0, 12);
  const take = async () => {
    if (await act("/api/profile/save", { id: s.profile, resolvers: good.map((r) => r.addr) })) say(t("res.taken", { n: num(good.length) }));
  };
  const text = { done: num(s.done), of: num(s.of), usable: num(s.usable) };
  return h("section", { class: "card scan" }, h("progress", { max: s.of || 1, value: s.done }),
    h("div", { class: "line" }, h("b", {}, t(s.running ? "res.scanning" : "res.scanned", text)), good.length > 0 && button(t("res.take", { n: num(good.length) }), take, { look: "accent" })),
    why, h("div", { class: "chips" }, good.map((r) => h("span", { class: "chip" }, ltr(r.addr.replace(/:53$/, "")), " ", h("small", {}, ltr(`${num(r.rtt_ms)} ms`))))));
}

// ---- rules ----

function rules() {
  const p = active();
  if (!isOurs(p)) return heading(t("nav.rules"), t("rules.not_artery"));
  const now = () => active().rules;
  const save = (list, rest) => act("/api/profile/save", { id: p.id, rules: list, ...rest });
  const box = h("input", { dir: "ltr", placeholder: t("rules.add.hint"), "aria-label": t("rules.add") });
  const kindOf = (v) => (/^[\d.]+(\/\d+)?$/.test(v) || v.includes(":") && !v.includes("//") ? "ip-cidr" : "domain-suffix");
  const add = async (e) => {
    e.preventDefault();
    const value = box.value.trim();
    const action = active().rules_default === "direct" ? "tunnel" : "direct";
    if (value && await save([...now(), { kind: kindOf(value), value, action }])) box.value = "";
  };
  const ready = [["rules.iran", [["domain-suffix", "ir"]]], ["rules.lan", [["ip-cidr", "10.0.0.0/8"], ["ip-cidr", "172.16.0.0/12"], ["ip-cidr", "192.168.0.0/16"], ["domain", "localhost"]]]];
  const missing = (set) => set.filter(([kind, value]) => !now().some((r) => r.kind === kind && r.value === value)).map(([kind, value]) => ({ kind, value, action: "direct" }));
  const way = (chosen, pick, name) => choice([["tunnel", t("tunnel")], ["direct", t("direct")]], chosen, pick, name);
  const row = (r, i) => h("li", {}, h("span", { class: "muted count" }, num(i + 1)), h("div", { class: "who-text" }, h("b", {}, ltr(r.value)), h("small", {}, t(`rules.kind.${r.kind}`))),
    way(r.action, (action) => save(now().map((o, j) => (j === i ? { ...o, action } : o))), r.value),
    i > 0 ? signButton("up", t("rules.up", { name: r.value }), () => save(now().toSpliced(i, 1).toSpliced(i - 1, 0, r)), `up${i}`) : h("span", { class: "gap" }),
    signButton("trash", t("rules.remove", { name: r.value }), () => save(now().toSpliced(i, 1)), `rm${i}`));
  return [notice(), heading(t("nav.rules"), t("rules.caption")),
    h("form", { class: "add", onsubmit: add }, box, h("button", { type: "submit" }, icon("plus"), h("span", {}, t("rules.add")))),
    live(() => [now(), active().rules_default], () => [
      h("div", { class: "chips" }, ready.filter(([, set]) => missing(set).length).map(([name, set]) => button(t(name), () => save([...now(), ...missing(set)]), { look: "chip", sign: "plus" }))),
      h("ul", { class: "rows" }, now().map(row), h("li", { class: "rest" }, h("span", { class: "count" }), h("div", { class: "who-text" }, h("b", {}, t("rules.default")), h("small", {}, t(`rules.default.${active().rules_default}`))),
        way(active().rules_default, (to) => save(now(), { rules_default: to }), t("rules.default")), h("span", { class: "gap" }), h("span", { class: "gap" })))]),
    h("p", { class: "muted" }, t("rules.note"))];
}

// ---- activity ----

let log = [];
let onlyProblems = false;

async function readLog() {
  const seq = log.at(-1)?.seq ?? 0;
  const more = await call(`/api/log?after=${seq}`).catch(() => []);
  if (more.length) {
    log = [...log, ...more].slice(-500);
    show();
  }
}

function activity() {
  const shown = () => log.filter((l) => !onlyProblems || l.level === "error" || l.level === "warn").slice(-200).reverse();
  const time = (at) => new Date(at).toLocaleTimeString(lang(), { hour12: false });
  const checking = () => (scanOf(active())?.kind === "check" ? scanOf(active()) : null);
  readLog();
  return [notice(), heading(t("nav.activity"), t("act.caption"),
    live(() => [onlyProblems, checking()?.running, isOurs(active())], () => [
      choice([[false, t("act.all")], [true, t("act.problems")]], onlyProblems, (on) => { onlyProblems = on; show(); }, t("nav.activity")),
      button(t("act.copy"), () => copy(shown().reverse().map((l) => `${new Date(l.at).toISOString()} ${l.level} ${l.text}`).join("\n")), { sign: "copy" }),
      isOurs(active()) && button(t("act.check"), () => act("/api/check", { id: state.active }), { sign: "activity", look: "accent", off: checking()?.running })])),
    live(checking, () => {
      const c = checking();
      if (!c) return null;
      if (c.failure) return h("p", { class: "notice bad" }, icon("warn"), problem(c.failure));
      return h("section", { class: "card scan" }, h("progress", { max: c.of || 1, value: c.done }), h("b", {}, c.running ? t("act.checking", { n: num(c.of || active().resolvers.length) }) : t("res.scanned", { usable: num(c.usable), of: num(c.of) })),
        !c.running && c.usable === 0 && c.verdict && h("p", {}, t(`why.${c.verdict}`)),
        h("ul", { class: "rows plain" }, c.rows.map((r) => h("li", {}, h("i", { class: `dot ${r.tunnel_ok ? "good" : "bad"}` }), h("div", { class: "who-text" }, ltr(r.addr, "mono")), h("span", { class: "state" }, t(`verdict.${r.verdict}`)), h("span", { class: "rtt" }, r.rtt_ms > 0 && ltr(`${num(r.rtt_ms)} ms`))))));
    }),
    live(() => [log.at(-1)?.seq, onlyProblems], () => (shown().length
      ? h("ol", { class: "log" }, shown().map((l) => h("li", { class: l.level }, h("time", { dir: "ltr" }, time(l.at)), h("i", { class: `dot ${l.level}` }), ltr(l.text))))
      : h("p", { class: "muted" }, t("act.none"))))];
}

// ---- settings ----

function settings() {
  const set = (v) => act("/api/settings", v);
  const line = (name, why, control) => h("label", { class: "line" }, h("span", {}, h("b", {}, name), why && h("small", {}, why)), control);
  const fact = (name, value, ...more) => h("div", { class: "line" }, h("span", {}, h("b", {}, name)), h("span", { class: "fact" }, value, more));
  return [heading(t("nav.settings"), ""),
    h("section", { class: "card" }, h("div", { class: "card-head" }, h("div", {}, h("h2", {}, t("set.profiles")), h("p", { class: "muted" }, t("set.profiles.caption"))),
      h("div", { class: "actions" }, button(t("set.server"), serverDialog, { sign: "server" }), button(t("set.new"), addDialog, { sign: "plus", look: "accent" }))),
      live(() => [state.profiles, state.active, lang()], () => h("ul", { class: "rows plain" }, state.profiles.map((p) => h("li", {}, h("i", { class: `dot ${p.id === state.active ? "good" : ""}` }),
        h("div", { class: "who-text" }, h("b", {}, p.name), ltr(p.domain, "mono")), h("span", { class: "state" }, p.id === state.active && t("set.active")),
        signButton("edit", `${t("set.edit")} ${p.name}`, () => editDialog(p)), isOurs(p) && signButton("share", `${t("set.share")} ${p.name}`, () => shareDialog(p)), signButton("trash", `${t("set.delete")} ${p.name}`, () => deleteDialog(p))))))),
    live(() => [state.settings, state.autostart], () => h("section", { class: "card" }, h("h2", {}, t("set.app")),
      h("div", { class: "line" }, h("span", {}, h("b", {}, t("set.lang"))), choice([["en", "English"], ["fa", "فارسی"]], lang(), (v) => set({ lang: v }), t("set.lang"))),
      line(t("set.motion"), t("set.motion.why"), toggle(state.settings.motion, (on) => set({ motion: on }), t("set.motion"))),
      line(t("set.autostart"), t("set.autostart.why"), toggle(state.autostart, (on) => set({ autostart: on }), t("set.autostart"))),
      line(t("set.connect"), t("set.connect.why"), toggle(state.settings.connect, (on) => set({ connect: on }), t("set.connect"))))),
    h("section", { class: "card" }, h("h2", {}, t("set.about")), fact(t("set.version"), ltr(state.version)), fact(t("set.engine"), ltr(state.engine_version || "–")),
      fact(t("set.source"), ltr("github.com/justbehrad/artery-dns", "mono"), signButton("copy", t("copy"), () => copy("https://github.com/justbehrad/artery-dns"))),
      fact(t("set.data"), ltr(state.data, "mono"), signButton("folder", t("set.open"), () => act("/api/reveal", { what: "data" }))),
      h("div", { class: "line" }, h("span", {}, h("b", {}, t("set.quit")), h("small", {}, t("set.quit.why"))), button(t("set.quit"), () => act("/api/quit"), { sign: "power" })))];
}

// ---- dialogs ----

function editDialog(p) {
  const old = p ?? { name: "", domain: "", resolvers: ["1.1.1.1", "8.8.8.8", "9.9.9.9"], socks_port: 1080, http_port: 8080, dns_port: 0, system_proxy: false, style: "balanced", sni: "", engine: "artery" };
  dialog(t(p ? "edit.title" : "edit.new"), (close) => {
    const input = (name, attrs = {}) => h("input", { name, value: old[name] ?? "", autocomplete: "off", spellcheck: "false", ...attrs });
    const port = (name) => input(name, { type: "number", min: 0, max: 65535, dir: "ltr" });
    const submit = async (e) => {
      e.preventDefault();
      const f = new FormData(e.target);
      const v = { id: p?.id ?? "", system_proxy: f.has("system_proxy"), resolvers: f.get("resolvers").split(/[\s,;]+/) };
      for (const k of ["name", "domain", "key", "style", "sni", "engine"]) v[k] = f.get(k);
      for (const k of ["socks_port", "http_port", "dns_port"]) v[k] = Number(f.get(k));
      try {
        const { id } = await call("/api/profile/save", v);
        if (!p && !running()) await call("/api/settings", { profile: id });
        close();
        say(t("saved"));
        refresh();
      } catch (x) {
        error.textContent = problem(x);
        error.scrollIntoView({ block: "nearest" });
      }
    };
    const error = h("p", { class: "bad", role: "alert" });
    const options = (list, chosen) => list.map(([value, text]) => h("option", { value, selected: value === chosen }, text));
    return h("form", { onsubmit: submit },
      field(t("edit.name"), input("name", { maxlength: 64, autofocus: !p })),
      field(t("edit.domain"), input("domain", { dir: "ltr", placeholder: "t.example.com" })),
      field(t("edit.key"), input("key", { type: "password", dir: "ltr", value: "", placeholder: p ? "••••••••" : "" }), t(p?.has_key ? "edit.key.keep" : "edit.key.hint")),
      field(t("edit.resolvers"), h("textarea", { name: "resolvers", dir: "ltr", rows: 4, spellcheck: "false", value: old.resolvers.join("\n") })),
      h("div", { class: "pair" }, field(t("edit.socks"), port("socks_port")), field(t("edit.http"), port("http_port"), t("edit.http.hint"))),
      state.can_proxy && h("label", { class: "line" }, h("span", {}, t("edit.proxy")), h("input", { type: "checkbox", role: "switch", class: "switch", name: "system_proxy", checked: old.system_proxy })),
      h("details", {}, h("summary", {}, t("edit.more")),
        field(t("edit.style"), h("select", { name: "style" }, options(["balanced", "stealth", "fast"].map((s) => [s, t(`style.${s}`)]), old.style))),
        field(t("edit.dns"), port("dns_port"), t("edit.dns.hint")),
        field(t("edit.sni"), input("sni", { dir: "ltr" }), t("edit.sni.hint")),
        field(t("edit.engine"), h("select", { name: "engine" }, options([["artery", "Artery"], ["masterdns", t("edit.engine.masterdns")]], old.engine)))),
      error, h("div", { class: "dialog-foot" }, button(t("cancel"), close), h("button", { type: "submit", class: "accent" }, t("save"))));
  });
}

function shareDialog(p) {
  dialog(t("share.title", { name: p.name }), (close) => {
    const box = h("textarea", { dir: "ltr", readonly: true, rows: 4, "aria-label": "artery://" });
    call("/api/profile/share", { id: p.id }).then((v) => { box.value = v.link; box.select(); }, (e) => say(problem(e), true));
    return [h("p", {}, t("share.text")), box, h("div", { class: "dialog-foot" }, button(t("close"), close), button(t("copy"), () => copy(box.value), { look: "accent", sign: "copy" }))];
  });
}

function deleteDialog(p) {
  dialog(t("delete.title", { name: p.name }), (close) => [h("p", {}, t("delete.text")),
    h("div", { class: "dialog-foot" }, button(t("cancel"), close), button(t("set.delete"), async () => { close(); await act("/api/profile/delete", { id: p.id }); }, { look: "accent", sign: "trash" }))]);
}

function addDialog() {
  dialog(t("set.new"), (close) => [importBox(close), h("div", { class: "dialog-foot" }, button(t("hello.manual"), () => { close(); editDialog(); }, { sign: "edit" }))]);
}

/** Takes a link, a config or a file with one. */
function importBox(done) {
  const box = h("textarea", { dir: "ltr", rows: 4, spellcheck: "false", placeholder: t("hello.link.hint"), "aria-label": t("hello.link") });
  const error = h("p", { class: "bad", role: "alert" });
  const take = async (text) => {
    try {
      await call("/api/import", { text });
      done?.();
      view = "home";
      refresh();
    } catch (e) {
      error.textContent = problem(e);
    }
  };
  const read = async (file) => file && take(await file.text());
  const pick = h("input", { type: "file", hidden: true, accept: ".json,.toml,.txt,.conf", onchange: (e) => read(e.target.files[0]) });
  const area = h("div", { class: "drop",
    ondragover: (e) => { e.preventDefault(); area.classList.add("over"); },
    ondragleave: () => area.classList.remove("over"),
    ondrop: (e) => { e.preventDefault(); area.classList.remove("over"); const f = e.dataTransfer.files[0]; if (f) read(f); else box.value = e.dataTransfer.getData("text"); } },
  h("p", {}, t("hello.link.why")), box, error,
  h("div", { class: "actions" }, pick, button(t("hello.file"), () => pick.click(), { sign: "folder" }), button(t("hello.import"), () => take(box.value), { look: "accent" })));
  return area;
}

function serverDialog() {
  const box = dialog(t("srv.title"), (close) => {
    const error = h("p", { class: "bad", role: "alert" });
    const submit = async (e) => {
      e.preventDefault();
      const f = new FormData(e.target);
      try {
        const v = await call("/api/server", { domain: f.get("domain"), address: f.get("address") });
        box.querySelector("form").replaceWith(h("div", { class: "steps" }, serverSteps(v, close)));
        refresh();
      } catch (x) {
        error.textContent = problem(x);
      }
    };
    return h("form", { onsubmit: submit }, h("p", {}, t("srv.text")),
      field(t("srv.domain"), h("input", { name: "domain", dir: "ltr", placeholder: "t.example.com", autofocus: true, spellcheck: "false", autocomplete: "off" }), t("srv.domain.hint")),
      field(t("srv.address"), h("input", { name: "address", dir: "ltr", placeholder: "203.0.113.10", spellcheck: "false", autocomplete: "off" }), t("srv.address.hint")),
      error, h("div", { class: "dialog-foot" }, button(t("cancel"), close), h("button", { type: "submit", class: "accent" }, t("srv.create"))));
  });
}

function serverSteps(v, close) {
  const code = (text) => h("div", { class: "code" }, h("code", { dir: "ltr" }, text), signButton("copy", t("copy"), () => copy(text)));
  const step = (name, ...rest) => h("section", {}, h("h3", {}, t(name)), h("p", { class: "muted" }, t(`${name}.why`)), rest);
  const quoted = state.platform === "windows" ? `"${v.file}"` : `'${v.file.replaceAll("'", "'\\''")}'`;
  const at = v.address.includes(":") ? `[${v.address}]` : v.address;
  return [
    step("srv.records", h("table", {}, h("tr", {}, ["srv.name", "srv.type", "srv.value"].map((k) => h("th", {}, t(k)))),
      v.records.map(([name, type, value]) => h("tr", {}, [name, type, value].map((x, i) => h("td", {}, ltr(x, "mono"), i !== 1 && signButton("copy", `${t("copy")} ${x}`, () => copy(x)))))))),
    step("srv.copy", code(`scp ${quoted} root@${at}:/root/server.json`), button(t("srv.folder"), () => act("/api/reveal", { what: "servers" }), { sign: "folder" })),
    step("srv.install", code("curl -fsSL https://raw.githubusercontent.com/justbehrad/artery-dns/main/scripts/install-server.sh -o install-server.sh\nsh install-server.sh --config /root/server.json")),
    step("srv.test", button(t("act.check"), async () => { close(); go("activity"); await act("/api/check", { id: v.id }); }, { look: "accent", sign: "activity" })),
    h("div", { class: "dialog-foot" }, button(t("done"), () => { close(); go("home"); })),
  ];
}

function hello() {
  const card = (sign, name, ...rest) => h("article", { class: "card" }, h("i", { class: "badge" }, icon(sign)), h("h2", {}, t(name)), rest);
  return [h("div", { class: "hello-head" }, h("div", {}, h("h1", {}, t("hello.title")), h("p", {}, t("hello.text")),
    choice([["en", "English"], ["fa", "فارسی"]], lang(), (v) => act("/api/settings", { lang: v }), t("set.lang"))), heart()),
  h("section", { class: "cards" }, card("link", "hello.link", importBox()),
    card("server", "hello.own", h("p", {}, t("hello.own.why")), button(t("srv.title"), serverDialog)),
    card("edit", "hello.manual", h("p", {}, t("hello.manual.why")), button(t("edit.new"), () => editDialog())))];
}

// ---- start ----

addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.target.closest("input, textarea, select, dialog")) return;
  const name = ["home", "resolvers", "rules", "activity", "settings"][Number(e.key) - 1];
  if (name && state) go(name);
});
// A file dropped next to the box must not replace the page.
for (const kind of ["dragover", "drop"]) addEventListener(kind, (e) => e.preventDefault());

const code = location.hash.slice(1);
if (code) {
  history.replaceState(null, "", "/");
  try {
    token = (await call("/api/enter", { code })).token;
    store.set("token", token);
  } catch { /* the page says that it has no connection */ }
}
poll();
