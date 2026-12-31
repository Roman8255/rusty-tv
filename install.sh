#!/bin/sh
# Installs the newest Rusty TV release for this computer (Linux or macOS).
#   curl -fsSL https://raw.githubusercontent.com/Roman8255/rusty-tv/main/install.sh | sh
# RUSTY_TV_VERSION=0.1.0 picks a version, RUSTY_TV_BIN another folder than ~/.local/bin.
# For a whole Raspberry Pi TV run packaging/kiosk/install.sh instead.
set -eu

say() { printf '%s\n' "$*"; }
die() { printf 'Rusty TV: %s\n' "$*" >&2; exit 1; }

fetch() {
    case $repo in
    https://*) curl -fsSL --retry 2 --proto =https --proto-redir =https "$@" ;;
    *) curl -fsSL "$@" ;;
    esac
}

# All in a function, so a download cut off half way runs nothing.
main() {
    repo=${RUSTY_TV_URL:-https://github.com/Roman8255/rusty-tv}
    bin=${RUSTY_TV_BIN:-$HOME/.local/bin}
    command -v curl >/dev/null || die "curl is needed"

    case $(uname -s) in
    Linux) os=linux ;;
    Darwin) os=macos ;;
    *) die "no build for $(uname -s); on Windows use install.ps1" ;;
    esac
    case $(uname -m) in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    armv7* | armv8l) arch=armv7 ;;
    *) die "no build for $(uname -m)" ;;
    esac
    # A 64-bit kernel under a 32-bit system, as on older Raspberry Pi OS.
    if [ "$os-$arch" = linux-aarch64 ] && [ "$(getconf LONG_BIT)" = 32 ]; then arch=armv7; fi
    # A terminal running under Rosetta reports Intel on Apple Silicon.
    if [ "$os-$arch" = macos-x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then arch=aarch64; fi
    name=rusty-tv-$os-$arch

    version=${RUSTY_TV_VERSION:-}
    if [ -z "$version" ]; then
        latest=$(fetch -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || die "cannot reach $repo"
        case $latest in
        */releases/tag/v*) version=${latest##*/releases/tag/v} ;;
        *) die "there is no release yet" ;;
        esac
    fi

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    say "Downloading Rusty TV $version ($os, $arch)"
    release=$repo/releases/download/v$version
    fetch -o "$tmp/$name.tar.gz" "$release/$name.tar.gz" || die "no download for $name $version"
    fetch -o "$tmp/SHA256SUMS" "$release/SHA256SUMS" || die "no checksums for $version"
    grep " [ *]$name.tar.gz\$" "$tmp/SHA256SUMS" >"$tmp/sum" || die "no checksum for $name"
    if command -v sha256sum >/dev/null; then check="sha256sum -c"; else check="shasum -a 256 -c"; fi
    (cd "$tmp" && $check sum >/dev/null) || die "the download is damaged (checksum differs)"
    tar -xzf "$tmp/$name.tar.gz" -C "$tmp"

    # Versions from before --version would open a window, so it gets a moment and no screen.
    got=$(DISPLAY='' WAYLAND_DISPLAY='' "$tmp/$name/rusty-tv" --version) ||
        die "it does not start; on Linux install libxkbcommon0 and libasound2"
    [ "$got" = "rusty-tv $version" ] || die "unexpected program: $got"

    mkdir -p "$bin"
    cp "$tmp/$name/rusty-tv" "$bin/.rusty-tv.new"
    chmod 755 "$bin/.rusty-tv.new"
    mv -f "$bin/.rusty-tv.new" "$bin/rusty-tv"

    if [ "$os" = linux ]; then
        data=${XDG_DATA_HOME:-$HOME/.local/share}
        mkdir -p "$data/applications" "$data/icons/hicolor/256x256/apps"
        cp "$tmp/$name/rusty-tv.png" "$data/icons/hicolor/256x256/apps/"
        sed "s|^Exec=rusty-tv|Exec=$bin/rusty-tv|" "$tmp/$name/rusty-tv.desktop" >"$data/applications/rusty-tv.desktop"
    fi

    say "Installed $bin/rusty-tv"
    case :$PATH: in
    *":$bin:"*) say "Start it with: rusty-tv" ;;
    *) say "Start it with: $bin/rusty-tv" ;;
    esac
}

main
