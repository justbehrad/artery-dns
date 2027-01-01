#!/bin/sh
# artery installer for Android/Termux — builds the client from source and
# prints how to point Android apps at the local SOCKS5/HTTP proxies.
#
# What it does (idempotent — safe to re-run):
#   1. pkg installs: clang, git, curl (Termux user repo, no root)
#   2. installs the Blood toolchain into ~/.local/blood (SHA256-verified
#      tarball from the official GitHub release; NOT piped into a shell)
#   3. clones (or updates) the artery repo into ~/artery-dns
#   4. sanity: blood check + blood test --engine vm
#      (Termux often has no lld and no native toolchain target — the VM test
#      engine needs neither. `blood test` WITHOUT --engine vm may fail here;
#      that is an environment limit, not a code failure. Documented in
#      docs/DEPLOY.md §Termux.)
#   5. blood build -o artery  (needs clang 16+; Termux clang qualifies)
#   6. prints the SOCKS listen hint for pairing with Android apps
#
# Honest caveats (verified by reading, 2027-01 — re-check on your device):
#   * The prebuilt Blood toolchain tarball targets glibc; stock Termux runs
#     Bionic. If `blood --version` fails after step 2, use the proot-distro
#     route in docs/DEPLOY.md (a stock Debian inside Termux — glibc by
#     definition) and re-run this script inside it; everything below works
#     unchanged there.
#   * Building the client on-device takes a few minutes and ~1 GB of storage.
#     Keep Termux on battery "Unrestricted" so Android does not kill it.
#
# Usage (inside Termux):
#   sh install-termux.sh [--repo OWNER/REPO] [--dir ~/artery-dns] [--skip-tests]
set -eu

REPO="justbehrad/artery-dns"
SRC_DIR="$HOME/artery-dns"
BLOOD_VER="0.0.30"
SKIP_TESTS=0

while [ $# -gt 0 ]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --dir) SRC_DIR="$2"; shift 2 ;;
    --skip-tests) SKIP_TESTS=1; shift ;;
    *) printf 'install-termux: unknown flag: %s\n' "$1" >&2; exit 1 ;;
  esac
done

say() { printf '%s\n' "$*"; }
die() { printf 'install-termux: %s\n' "$*" >&2; exit 1; }

command -v pkg >/dev/null 2>&1 || die "this script targets Termux (no pkg found)"

say "== artery Termux installer =="
say "-- installing packages (clang, git, curl)"
pkg install -y clang git curl || die "pkg install failed (run: pkg update && pkg upgrade first)"

# --- Blood toolchain into ~/.local/blood (download + SHA256, no curl|sh) ----
if [ -x "$HOME/.local/blood/blood" ] && "$HOME/.local/blood/blood" --version >/dev/null 2>&1; then
  say "-- blood toolchain already present: $("$HOME/.local/blood/blood" --version)"
else
  say "-- installing Blood $BLOOD_VER into ~/.local/blood"
  platform=$(uname -sm)
  case "$platform" in
    "Linux aarch64") host=linux-arm64 ;;
    "Linux x86_64") host=linux-x86_64 ;;
    *) die "no prebuilt blood $BLOOD_VER for $platform (try the proot-distro route in docs/DEPLOY.md)" ;;
  esac
  dir="$HOME/.local/blood"
  [ -e "$dir" ] || [ -L "$dir" ] && die "$dir exists but blood does not run — remove it and re-run, or fix your PATH"
  mkdir -p "$HOME/.local"
  tmp=$(mktemp -d "$HOME/.local/blood.XXXXXX")
  archive="blood-$BLOOD_VER-$host.tar.gz"
  base="https://github.com/anomalyco/blood/releases/download/v$BLOOD_VER"
  curl -fsSL "$base/$archive" -o "$tmp/$archive" || die "download failed"
  curl -fsSL "$base/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt" || die "SHA256SUMS.txt download failed"
  ( cd "$tmp" && grep "  $archive\$" SHA256SUMS.txt > archive.sha256 \
      && (sha256sum -c archive.sha256 >/dev/null || shasum -a 256 -c archive.sha256 >/dev/null) ) \
    || die "checksum mismatch for the blood toolchain — refusing to install"
  mkdir -m 0755 "$tmp/install"
  tar -xzf "$tmp/$archive" -C "$tmp/install" || die "extract failed"
  [ -x "$tmp/install/blood" ] || die "unexpected archive layout (no blood at the root)"
  mv "$tmp/install" "$dir" || die "move into $dir failed"
  rm -rf "$tmp"
fi
export PATH="$HOME/.local/blood:$PATH"
blood --version || die "blood does not run on stock Termux (Bionic vs glibc) — use the proot-distro route in docs/DEPLOY.md"

# --- source ------------------------------------------------------------------
if [ -d "$SRC_DIR/.git" ]; then
  say "-- updating existing checkout at $SRC_DIR"
  git -C "$SRC_DIR" fetch --depth=1 origin || die "git fetch failed"
  git -C "$SRC_DIR" reset --hard origin/HEAD || git -C "$SRC_DIR" reset --hard origin/main || die "git reset failed"
else
  say "-- cloning $REPO into $SRC_DIR"
  git clone --depth=1 "https://github.com/$REPO" "$SRC_DIR" || die "git clone failed"
fi
cd "$SRC_DIR"

# --- sanity: check + tests on the VM engine ----------------------------------
say "-- blood check"
blood check || die "blood check failed"
if [ "$SKIP_TESTS" != 1 ]; then
  say "-- blood test --engine vm (native engine often unavailable on Termux: no lld)"
  blood test --engine vm || die "tests failed on the VM engine"
else
  say "-- skipping tests (--skip-tests)"
fi

# --- build --------------------------------------------------------------------
say "-- blood build -o artery"
blood build -o artery || die "build failed (clang too old? pkg upgrade clang)"
say "-- built: $SRC_DIR/artery"

# --- pairing hint --------------------------------------------------------------
say ""
say "== next steps =="
say "1) create/keep your client config, then run:"
say "     $SRC_DIR/artery client --config client.json --hud"
say "   (default listeners: SOCKS5 127.0.0.1:1080, HTTP 127.0.0.1:8080 —"
say "    enable the HTTP proxy in client.json: \"http_listen\": \"127.0.0.1:8080\")"
say "2) pair an Android app with the SOCKS5 listener, e.g.:"
say "     - SocksDroid / Every Proxy: point them at 127.0.0.1:1080"
say "     - Firefox (beta/nightly about:config): network.proxy.socks=127.0.0.1,"
say "       network.proxy.socks_port=1080, network.proxy.socks_remote_dns=true"
say "3) keep Termux alive: Android Settings > Apps > Termux > Battery >"
say "   Unrestricted, plus 'termux-wake-lock' while the client runs."
say "Full Persian walkthrough: docs/GUIDE-FA.md"
