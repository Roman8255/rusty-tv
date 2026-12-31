#!/usr/bin/env bash
# Draws the README pictures from made-up demo data: scripts/screenshots.sh [out-dir]
# APP is the built binary. The phone pictures need python3 with Playwright.
set -euo pipefail
out=${1:-shots}
app=${APP:-target/release/rusty-tv}
real_home=$HOME
home=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && kill "$pid" 2>/dev/null; rm -rf "$home"' EXIT
mkdir -p "$out"
export RUSTY_TV_DEMO=1 HOME="$home" XDG_CONFIG_HOME="$home/config" APPDATA="$home/appdata"

for view in home settings search apps qr wallpaper; do
    RUSTY_TV_PORT=8791 RUSTY_TV_SCREENSHOT="$out/$view.png" RUSTY_TV_SCREENSHOT_VIEW="$view" "$app"
    test -s "$out/$view.png"
done

# The phone remote, served by a running app and opened in a phone-sized browser.
RUSTY_TV_PORT=8792 "$app" &
pid=$!
token=
for _ in $(seq 100); do
    token=$(cat "$home"/config/rusty-tv/token "$home/Library/Application Support/rusty-tv/token" 2>/dev/null || true)
    [ -n "$token" ] && curl -fs -o /dev/null http://127.0.0.1:8792/ && break
    sleep 0.2
done
# Playwright looks for its browser under the real home.
HOME="$real_home" python3 "$(dirname "$0")/phone_shots.py" "http://127.0.0.1:8792/" "$token" "$out"
