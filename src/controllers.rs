//! Gamepads and the TV's own remote (HDMI-CEC). Both only send `Key`s to the app,
//! and both are off until switched on in Settings.
use crate::model::Key;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Stick travel that counts as a press, and where it counts as released.
const PUSHED: f32 = 0.6;
const RELEASED: f32 = 0.3;

/// Turns one analogue axis into single presses.
#[derive(Default)]
struct Stick(i8);

impl Stick {
    fn moved(&mut self, value: f32, negative: Key, positive: Key) -> Option<Key> {
        let now = if value >= PUSHED {
            1
        } else if value <= -PUSHED {
            -1
        } else if value.abs() < RELEASED {
            0
        } else {
            self.0
        };
        let changed = now != self.0;
        self.0 = now;
        match now {
            1 if changed => Some(positive),
            -1 if changed => Some(negative),
            _ => None,
        }
    }
}

/// A button by the number the Linux joystick driver gives it on common pads.
fn linux_button(number: u8) -> Option<Key> {
    Some(match number {
        0 => Key::Ok,
        1 => Key::Back,
        2 => Key::Menu,
        3 => Key::Search,
        6 => Key::Apps,
        7 => Key::Menu,
        8 => Key::Home,
        _ => return None,
    })
}

/// One 8 byte event of `/dev/input/js*`.
fn linux_event(data: [u8; 8], sticks: &mut [Stick; 8]) -> Option<Key> {
    let value = i16::from_ne_bytes([data[4], data[5]]);
    let (kind, number) = (data[6], data[7]);
    match kind {
        1 if value != 0 => linux_button(number),
        2 => {
            let (negative, positive) = match number {
                0 | 6 => (Key::Left, Key::Right),
                1 | 7 => (Key::Up, Key::Down),
                _ => return None,
            };
            let travel = f32::from(value) / f32::from(i16::MAX);
            sticks[usize::from(number)].moved(travel, negative, positive)
        }
        _ => None,
    }
}

/// Reads every joystick device, each on a thread of its own, until `stop`.
fn linux_pads(tx: Sender<Key>, wake: Waker, stop: Arc<AtomicBool>) {
    let mut open: Vec<(std::path::PathBuf, std::thread::JoinHandle<()>)> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        open.retain(|(_, reader)| !reader.is_finished());
        for n in 0..4 {
            let path = std::path::PathBuf::from(format!("/dev/input/js{n}"));
            if open.iter().any(|(p, _)| *p == path) {
                continue;
            }
            let Ok(mut device) = std::fs::File::open(&path) else {
                continue;
            };
            let (tx, wake, stop) = (tx.clone(), wake.clone(), stop.clone());
            let reader = std::thread::spawn(move || {
                let mut sticks: [Stick; 8] = Default::default();
                let mut data = [0u8; 8];
                while device.read_exact(&mut data).is_ok() && !stop.load(Ordering::Relaxed) {
                    if let Some(key) = linux_event(data, &mut sticks) {
                        if tx.send(key).is_err() {
                            return;
                        }
                        wake();
                    }
                }
            });
            open.push((path, reader));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn native_pads(tx: Sender<Key>, wake: Waker, stop: Arc<AtomicBool>) {
    use gilrs::{Axis, Button, EventType, Gilrs};
    let Ok(mut pads) = Gilrs::new() else {
        return;
    };
    let mut sticks: [Stick; 2] = Default::default();
    while !stop.load(Ordering::Relaxed) {
        let Some(event) = pads.next_event_blocking(Some(Duration::from_millis(500))) else {
            continue;
        };
        let key = match event.event {
            EventType::ButtonPressed(button, _) => match button {
                Button::South => Some(Key::Ok),
                Button::East => Some(Key::Back),
                Button::West | Button::Start => Some(Key::Menu),
                Button::North => Some(Key::Search),
                Button::Select => Some(Key::Apps),
                Button::Mode => Some(Key::Home),
                Button::DPadUp => Some(Key::Up),
                Button::DPadDown => Some(Key::Down),
                Button::DPadLeft => Some(Key::Left),
                Button::DPadRight => Some(Key::Right),
                _ => None,
            },
            EventType::AxisChanged(Axis::LeftStickX, v, _) => {
                sticks[0].moved(v, Key::Left, Key::Right)
            }
            // Up is positive here.
            EventType::AxisChanged(Axis::LeftStickY, v, _) => {
                sticks[1].moved(v, Key::Down, Key::Up)
            }
            _ => None,
        };
        if let Some(key) = key {
            if tx.send(key).is_err() {
                return;
            }
            wake();
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native_pads(_: Sender<Key>, _: Waker, _: Arc<AtomicBool>) {}

pub fn start_gamepads(tx: Sender<Key>, wake: Waker, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        // Both are compiled where they can be, so either one is checked here.
        if cfg!(any(windows, target_os = "macos")) {
            native_pads(tx, wake, stop);
        } else {
            linux_pads(tx, wake, stop);
        }
    });
}

/// A line of `cec-client` output such as `... key pressed: select (0)`.
fn cec_line(text: &str) -> Option<Key> {
    let name = text.split_once("key pressed: ")?.1;
    let name = name.split(" (").next()?.trim();
    Some(match name {
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "select" => Key::Ok,
        "exit" => Key::Back,
        "root menu" => Key::Home,
        "contents menu" | "setup menu" => Key::Menu,
        "play" | "pause" => Key::PlayPause,
        "forward" | "Fast forward" => Key::NextTrack,
        "backward" | "rewind" => Key::PrevTrack,
        "volume up" => Key::VolumeUp,
        "volume down" => Key::VolumeDown,
        "mute" => Key::Mute,
        _ => return None,
    })
}

/// Listens to the TV remote through libCEC's `cec-client`, if it is installed.
pub fn start_cec(tx: Sender<Key>, wake: Waker, stop: Arc<AtomicBool>) -> std::io::Result<()> {
    let mut child = Command::new("cec-client")
        .args(["-t", "p", "-o", "Rusty TV", "-d", "16"])
        // Kept open: it ends when its input does.
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let output = child.stdout.take();
    let ended = Arc::new(AtomicBool::new(false));
    let finished = ended.clone();
    std::thread::spawn(move || {
        let lines = output.into_iter().flat_map(|o| BufReader::new(o).lines());
        for text in lines.map_while(Result::ok) {
            if let Some(key) = cec_line(&text) {
                if tx.send(key).is_err() {
                    break;
                }
                wake();
            }
        }
        finished.store(true, Ordering::Relaxed);
    });
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) && !ended.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(500));
        }
        let _ = child.kill();
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_stick_presses_once() {
        let mut stick = Stick::default();
        let moves = [0.2, 0.7, 0.9, 0.5, 0.1, -0.8];
        let keys: Vec<Key> = moves
            .iter()
            .filter_map(|&v| stick.moved(v, Key::Left, Key::Right))
            .collect();
        assert_eq!(keys, [Key::Right, Key::Left]);
    }

    #[test]
    fn linux_events_become_keys() {
        let mut sticks = Default::default();
        let event = |value: i16, kind: u8, number: u8| {
            let v = value.to_ne_bytes();
            [0, 0, 0, 0, v[0], v[1], kind, number]
        };
        assert_eq!(linux_event(event(1, 1, 0), &mut sticks), Some(Key::Ok));
        assert_eq!(linux_event(event(0, 1, 0), &mut sticks), None);
        assert_eq!(linux_event(event(-32767, 2, 7), &mut sticks), Some(Key::Up));
        // The state sent when a device is opened is not a press.
        assert_eq!(linux_event(event(1, 0x81, 0), &mut sticks), None);
    }

    #[test]
    fn cec_output_becomes_keys() {
        let line = "DEBUG:   [ 1234]\tkey pressed: select (0)";
        assert_eq!(cec_line(line), Some(Key::Ok));
        assert_eq!(cec_line("key pressed: root menu (9)"), Some(Key::Home));
        assert_eq!(cec_line("key released: select (0)"), None);
    }
}
