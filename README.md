<div align="center">

<img src="assets/icon.png" width="112" alt="Rusty TV icon">

# Rusty TV

**Turn any screen into a smart TV, and any phone into its remote.**

One small native Rust app for the computer behind your television.

[![CI](https://github.com/Roman8255/rusty-tv/actions/workflows/ci.yml/badge.svg)](https://github.com/Roman8255/rusty-tv/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-ff9500.svg)](LICENSE)
![Linux | macOS | Windows](https://img.shields.io/badge/runs%20on-Linux%20%7C%20macOS%20%7C%20Windows-ff9500)

<img src="https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/home.png" alt="Home screen with clock, remote address, recent apps and all apps">

</div>

> **Early demo.** It works, but expect rough edges and changes.

## Install

Linux (x86_64, ARM64, ARMv7) and macOS (Apple silicon and Intel):

```sh
curl -fsSL https://raw.githubusercontent.com/Roman8255/rusty-tv/main/install.sh | sh
```

Windows 10 or newer (x86_64 and ARM64), in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Roman8255/rusty-tv/main/install.ps1 | iex
```

The script picks the build for your computer, checks its SHA-256 and installs it for your user only. You can also take an
archive from [Releases](https://github.com/Roman8255/rusty-tv/releases) yourself. A whole
[Raspberry Pi TV](#raspberry-pi-as-a-tv-kiosk) has its own script.

**Updates:** Rusty TV asks GitHub at start and every two hours whether there is a newer release. If so, a card appears at the
top right; select it and choose **Update now**. Nothing is installed without you. **Settings > Updates** shows your version,
checks on demand and turns the automatic check off.

## Any device

Built for whatever you already have: an old laptop, a mini PC, a Mac, a Raspberry Pi or an ARM board behind the TV.
The remote needs nothing installed: **any phone, tablet or laptop with a browser** on the same network will do.

| System  | Architectures          | Typical hardware                     |
| ------- | ---------------------- | ------------------------------------ |
| Linux   | x86_64, aarch64, armv7 | PCs, mini PCs, Raspberry Pi, TV boxes |
| macOS   | Apple silicon, Intel   | Mac mini, MacBook                    |
| Windows | x86_64, ARM64          | PCs, laptops, mini PCs               |

CI **builds** every one of these; most have not yet been tried on real hardware.

## Screenshots

CI draws these again, from made-up demo data, after every change on `main` that can alter them.

| Settings | Search |
| --- | --- |
| ![Settings row](https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/settings.png) | ![Search](https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/search.png) |

| Pair a phone | Wallpaper |
| --- | --- |
| ![QR code pairing](https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/qr.png) | ![Wallpaper](https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/wallpaper.png) |

| Remote | Trackpad | Keyboard |
| :---: | :---: | :---: |
| <img src="https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/phone-remote.png" width="240" alt="D-pad on the phone"> | <img src="https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/phone-trackpad.png" width="240" alt="Trackpad on the phone"> | <img src="https://raw.githubusercontent.com/Roman8255/rusty-tv/screenshots/phone-keyboard.png" width="240" alt="Keyboard on the phone"> |

## What it does

- **Your own footage** for those three: put `fire.mp4`, `rain.mp4` or `waterfall.mp4` into the `scenes` folder of Rusty TV's
  data directory and install `mpv`; the video then loops full screen with the app's sound.
- **Fireplace, Rain and Waterfall**: three scenes drawn and synthesized by the app itself, no files or network. Left and right
  change the scene, OK turns the sound off and on, Back leaves.
- **All apps in one window**, a grid you can search by typing: the first card in the Apps row.
- **All settings in one window**, sorted into sections and searchable by typing: the first card in the Settings row.
- **TV or desktop version:** YouTube opens its interface for televisions; switch it in Settings, under Apps.
- **Their logos** are not part of this project; they belong to the services. Each device fetches them once from the
  services' own sites and keeps them in the `logos` folder of the data directory.
- **TV services as apps:** Slovak and international ones open in their own window. They need your own account, and
  protected video needs a browser with Widevine.
- **A real TV home screen.** Recent apps, all your apps and settings in big rows, readable from the sofa.
- **Search** apps and settings from the top bar; typing on the phone starts it right away.
- **Live view in the remote:** the TV's screen on your phone or computer. Tap to click, hold for a right click, drag or use
  the wheel to scroll; on a computer the remote is laid out side by side and your keyboard types on the TV. Linux (wlroots
  Wayland or X11) and macOS with Screen Recording already allowed; not Windows yet. Off switch in Settings.
- **Phone remote in the browser.** Scan the QR code: arrows, trackpad with scrolling, live keyboard.
  The keyboard opens by itself with a text field on the TV and closes with it (home screen search, and apps in the Raspberry Pi kiosk).
- **Make it yours.** Accent color, interface size, 12/24 h clock, remote port, your own wallpaper sent from the phone.
- **Fast and light.** Native Rust with [egui](https://github.com/emilk/egui); it redraws only when something changes.
- **The mouse cursor stays out of the way:** it hides when you use the arrows or leave the trackpad alone.
- **Open apps switcher** (the Apps button on the phone, or `Tab`): jump between apps, close one, or return to the home screen.
  Web apps open full screen, each in its own browser profile, so you sign in once inside Rusty TV.
- **Light animations** for cards, lists and panels; switch them off in Settings for a slow computer.
- **Full screen** with `F` / `F11`, a setting to start that way, or `--fullscreen`.
- **Volume and playback** buttons on the phone.
- **Audio offset calibration:** a dot runs along a line and you move a click until it lands on it. On Linux (PulseAudio or PipeWire)
  the value is applied to the audio output, so players that follow the output latency shift their picture; this has not been tried on
  real hardware. macOS and Windows offer no such setting, so there it is only stored.
- **Your apps your way:** add web apps from the phone, favourite, move and hide apps (right-click, `M`, or Options on the phone).
- **Send from the phone:** a link to open, a file (saved to `Downloads/Rusty TV`), text for the clipboard, a note on screen.
- **Profiles and kids mode:** three profiles with their own app lists; kids mode shows only favourites until a parent PIN.
  Single apps can be locked with the same PIN (in the app's options).
- **Gamepad and TV remote (HDMI-CEC)**, off until you switch them on. CEC needs `cec-client` from libCEC.
- **Power:** quit, sleep, restart or shut down, a sleep timer, and starting with the computer.
- **Equalizer** (Linux with PipeWire): ten bands and a level, in Settings.
- **Screensaver** (a moving clock over your wallpaper photo, with the address and QR code to connect a phone) **and themes.**
- **System:** shortcuts to network and display settings, the Wake-on-LAN address, and casting receivers
  (AirPlay through [UxPlay](https://github.com/FDH2/UxPlay), DLNA through `gmediarender`, if installed).
- **Add-ons:** a `.json` file in the add-ons folder adds a tile: `{"name": "Jellyfin", "url": "http://..."}` or
  `{"name": "Kodi", "command": ["kodi"]}`.

Gamepads, CEC, casting and the power commands have not been tried on real hardware yet.
Kids mode limits what Rusty TV offers; it does not lock the computer. If the parent PIN is forgotten, remove `parent_pin` from `config.json`.

### Party games

Open **Hry** on the home screen. Everyone on the same network scans the QR code,
types a name and plays with their own phone as the controller, up to 12 people:
Človeče, Hady a rebríky, Farby, Lode, Kvíz, Kresli a hádaj, Bluf, Kto z nás,
Hadíky, Pong for four, Bomby and Reflex. The games are in Slovak.

Guests join with a room code that only lets them play: it gives no access to
the remote, the keyboard or files.

## Run

You need a stable [Rust toolchain](https://rustup.rs/). On Linux, first install `pkg-config` and the `libxkbcommon` and ALSA development
packages (`libxkbcommon-dev libasound2-dev` on Debian and Ubuntu).

```sh
cargo run --release
cargo run --release -- --fullscreen
```

The top bar shows the address of the remote and its PIN (port 6767; change it in Settings or with `RUSTY_TV_PORT`). Click it to get
the QR code. Whoever can see the screen and is on your network can pair.
The PIN stays the same between starts; **Change PIN** in that window makes a new one and disconnects every paired phone.

### macOS

Rusty TV is currently a plain binary, not an app bundle. To control other apps when it is started from a terminal, allow your terminal
app in System Settings > Privacy & Security > Accessibility.

### Linux

- At run time it needs `libxkbcommon`, ALSA (`libasound2`) and the usual X11 or Wayland and OpenGL/EGL libraries of a desktop system.
- Input to other apps goes through X11. In a Wayland session it reaches XWayland windows at most, not native Wayland ones.
- To start it at login, see [packaging/rusty-tv.desktop](packaging/rusty-tv.desktop).

Release archives are not code-signed or notarized, so macOS and Windows will warn before running them.

### Raspberry Pi as a TV (kiosk)

On a Raspberry Pi 4 with Raspberry Pi OS or Debian 12, as the user the TV should log in as:

```sh
git clone https://github.com/Roman8255/rusty-tv && cd rusty-tv
packaging/kiosk/install.sh
sudo reboot
```

It installs what is needed and the newest release of Rusty TV, and sets the Pi to start it alone on the screen. What it sets
up: every app opens fullscreen, an AirPlay receiver for mirroring from iPhone, iPad and Mac (no PIN: anyone on your network
can mirror to the TV), Bluetooth for passkey sign-in, Wi-Fi power saving off, and H.264 at up to 30 fps on YouTube. The app
updates itself from the TV; for changes to the kiosk setup run `git pull`, then the script again. `BUILD=1
packaging/kiosk/install.sh` builds your checkout instead of downloading (needs [Rust](https://rustup.rs)).

The session runs on Wayland (labwc): web apps draw to it directly, which is what makes Full HD video smooth on a
Pi 4. Rusty TV itself runs under XWayland; the phone's keys and trackpad go through the
compositor's virtual keyboard and pointer. The older X11 session is still installed: `SESSION=rusty-tv packaging/kiosk/install.sh`
switches back to it (there Chromium runs without GPU compositing).

## Security of the remote

The remote is for your home network only. It uses **plain HTTP**, so others on the same network who can watch the traffic can read what
you send, including what you type, and take over the pairing. Pairing uses a token (in the QR code) and a PIN (when you type the
address by hand). Anyone who is paired can move the pointer and type on your computer.
A paired phone can also open web pages and send files to the computer. Files are never opened without you choosing to.

**Never expose the port to the internet** (no port forwarding), and do not use it on public or untrusted Wi-Fi. See [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)

YouTube, Spotify, Netflix and Voyo are trademarks of their owners; Rusty TV is not affiliated with them.
