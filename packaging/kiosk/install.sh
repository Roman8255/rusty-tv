#!/bin/sh
# Turns a Raspberry Pi 4 (Raspberry Pi OS / Debian 12) into a Rusty TV: run it from the repository,
# as the user the TV should log in as. Safe to run again after `git pull`.
#   packaging/kiosk/install.sh
# It installs the newest release. `BUILD=1 packaging/kiosk/install.sh` builds this checkout instead.
# The session is Wayland (labwc). `SESSION=rusty-tv packaging/kiosk/install.sh` keeps the old X11 one.
set -eu
[ "$(id -u)" != 0 ] || { echo "Run as your own user, not as root: sudo is asked for where needed." >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
user=$(id -un)
share=/usr/local/share/rusty-tv
session=${SESSION:-rusty-tv-wayland}

sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends --no-upgrade \
    curl libxkbcommon0 libxkbcommon-x11-0 libasound2 \
    sddm labwc xwayland wtype iw \
    xserver-xorg openbox x11-utils x11-xserver-utils xdotool chromium \
    pipewire pipewire-pulse wireplumber bluez avahi-daemon \
    uxplay gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
    gstreamer1.0-libav gstreamer1.0-x gstreamer1.0-pulseaudio

# The program lives in your home, so that Rusty TV can update itself.
if [ "${BUILD:-}" = 1 ]; then
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends --no-upgrade \
        pkg-config libxkbcommon-dev libasound2-dev
    cargo=$(command -v cargo || echo "$HOME/.cargo/bin/cargo")
    [ -x "$cargo" ] || { echo "Install Rust first: https://rustup.rs" >&2; exit 1; }
    # Thin LTO and three jobs: the full release profile needs more memory and time than a Pi has.
    (cd "$repo" && CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 nice "$cargo" build --release --locked -j3)
    install -Dm755 "$repo/target/release/rusty-tv" "$HOME/.local/bin/rusty-tv"
else
    sh "$repo/install.sh"
fi

sudo install -m755 "$here/rusty-tv-session" /usr/local/bin/
sudo install -Dm644 "$here/rusty-tv.desktop" /usr/share/xsessions/rusty-tv.desktop
sudo install -m755 "$here/rusty-tv-wayland" "$here/rusty-tv-inside" /usr/local/bin/
sudo install -Dm644 "$here/rusty-tv-wayland.desktop" /usr/share/wayland-sessions/rusty-tv-wayland.desktop
sudo install -Dm644 "$here/labwc/rc.xml" "$share/labwc/rc.xml"

# Lighter video in Chromium, and H.264 on YouTube.
sudo install -Dm644 -t "$share/h264" "$here/h264/manifest.json" "$here/h264/h264.js"
sudo install -Dm644 "$here/zz-rusty-tv" /etc/chromium.d/zz-rusty-tv

# The window manager's own settings, plus: every app fills the screen (Chromium remembers its size).
sed 's|</applications>|  <application class="*" type="normal"><fullscreen>yes</fullscreen></application>\n</applications>|' \
    /etc/xdg/openbox/rc.xml | sudo tee "$share/openbox.xml" >/dev/null

# Wi-Fi power saving can delay what the phone sends. Off now and after reboots.
printf '[connection]\nwifi.powersave=2\n' |
    sudo install -Dm644 /dev/stdin /etc/NetworkManager/conf.d/rusty-tv-wifi.conf
for dev in /sys/class/net/wl*; do
    [ -e "$dev" ] && sudo /usr/sbin/iw dev "${dev##*/}" set power_save off 2>/dev/null || true
done

# Log in to the TV session by itself.
printf '[Autologin]\nUser=%s\nSession=%s\nRelogin=true\n' "$user" "$session" |
    sudo install -Dm644 /dev/stdin /etc/sddm.conf.d/autologin.conf
sudo systemctl enable sddm
sudo systemctl set-default graphical.target
# Bluetooth lets a phone sign in to web apps with a passkey (the QR code).
sudo systemctl enable --now bluetooth avahi-daemon

echo "Done. Reboot, or restart the TV session: sudo systemctl restart sddm"
