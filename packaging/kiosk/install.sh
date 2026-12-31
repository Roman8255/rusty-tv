#!/bin/sh
# Turns a Raspberry Pi 4 (Raspberry Pi OS / Debian 12) into a Rusty TV: run it from the repository,
# as the user the TV should log in as. Safe to run again after `git pull`.
#   packaging/kiosk/install.sh         everything
#   packaging/kiosk/install.sh --eq    also the HDMI equalizer
set -eu
[ "$(id -u)" != 0 ] || { echo "Run as your own user, not as root: sudo is asked for where needed." >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
user=$(id -un)
share=/usr/local/share/rusty-tv

sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends --no-upgrade \
    pkg-config libxkbcommon-dev libasound2-dev \
    sddm xserver-xorg openbox x11-utils x11-xserver-utils xdotool chromium \
    pipewire pipewire-pulse wireplumber bluez avahi-daemon \
    uxplay gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
    gstreamer1.0-libav gstreamer1.0-x gstreamer1.0-pulseaudio

cargo=$(command -v cargo || echo "$HOME/.cargo/bin/cargo")
[ -x "$cargo" ] || { echo "Install Rust first: https://rustup.rs" >&2; exit 1; }
# Thin LTO and three jobs: the full release profile needs more memory and time than a Pi has.
(cd "$repo" && CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 nice "$cargo" build --release --locked -j3)

sudo install -m755 "$repo/target/release/rusty-tv" "$here/rusty-tv-session" /usr/local/bin/
sudo install -Dm644 "$here/rusty-tv.desktop" /usr/share/xsessions/rusty-tv.desktop

# Lighter video in Chromium, and H.264 on YouTube.
sudo install -Dm644 -t "$share/h264" "$here/h264/manifest.json" "$here/h264/h264.js"
sudo install -Dm644 "$here/zz-rusty-tv" /etc/chromium.d/zz-rusty-tv

# The window manager's own settings, plus: every app fills the screen (Chromium remembers its size).
sed 's|</applications>|  <application class="*" type="normal"><fullscreen>yes</fullscreen></application>\n</applications>|' \
    /etc/xdg/openbox/rc.xml | sudo tee "$share/openbox.xml" >/dev/null

# Log in to the TV session by itself.
printf '[Autologin]\nUser=%s\nSession=rusty-tv\nRelogin=true\n' "$user" |
    sudo install -Dm644 /dev/stdin /etc/sddm.conf.d/autologin.conf
sudo systemctl enable sddm
sudo systemctl set-default graphical.target
# Bluetooth lets a phone sign in to web apps with a passkey (the QR code).
sudo systemctl enable --now bluetooth avahi-daemon

if [ "${1:-}" = --eq ]; then
    install -Dm644 "$here/hdmi-eq.conf" "$HOME/.config/pipewire/filter-chain.conf.d/90-hdmi-eq.conf"
    systemctl --user enable filter-chain.service
fi

echo "Done. Reboot, or restart the TV session: sudo systemctl restart sddm"
