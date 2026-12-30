//! Audio offset: the beat used to measure it and the one system that can apply it.
//!
//! The offset says how much later than the picture the sound arrives. It is
//! positive for sound that lags (a Bluetooth speaker, a slow soundbar).
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Seconds from one beat to the next.
pub const PERIOD: f64 = 1.2;
pub const LIMIT_MS: i32 = 500;
const CLICK: f64 = 0.03;

/// Where the marker is on the timeline, 0 to 1. The beat line is at 0.5.
pub fn marker(seconds: f64) -> f64 {
    (seconds / PERIOD).rem_euclid(1.0)
}

/// The sound to send out at `seconds`: a short click, emitted `offset_ms` ahead
/// of the moment the marker crosses the middle, to make up for late sound.
pub fn sample(seconds: f64, offset_ms: i32) -> f32 {
    let since = (seconds + f64::from(offset_ms) / 1000.0 - PERIOD / 2.0).rem_euclid(PERIOD);
    if since >= CLICK {
        return 0.0;
    }
    let fade = 1.0 - since / CLICK;
    ((since * 1500.0 * std::f64::consts::TAU).sin() * fade * 0.5) as f32
}

/// A running click track. Dropping it stops the sound.
pub struct Beat {
    offset: Arc<AtomicI32>,
    /// Time zero of both the sound and the picture.
    pub start: Instant,
    _stream: cpal::Stream,
}

impl Beat {
    pub fn set_offset(&self, ms: i32) {
        self.offset.store(ms, Ordering::Relaxed);
    }

    pub fn start(offset_ms: i32) -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use cpal::SampleFormat;

        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no audio output")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let offset = Arc::new(AtomicI32::new(offset_ms));
        let start = Instant::now();
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, offset.clone(), start),
            SampleFormat::I16 => stream::<i16>(&device, config, offset.clone(), start),
            SampleFormat::I32 => stream::<i32>(&device, config, offset.clone(), start),
            SampleFormat::U16 => stream::<u16>(&device, config, offset.clone(), start),
            other => return Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Beat {
            offset,
            start,
            _stream: stream,
        })
    }
}

fn stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    offset: Arc<AtomicI32>,
    start: Instant,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    use cpal::traits::DeviceTrait;
    let rate = f64::from(config.sample_rate);
    let channels = usize::from(config.channels).max(1);
    let mut frames = 0u64;
    let mut base: Option<f64> = None;
    let fill = move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
        // When the first sample of this buffer will be heard, as the system
        // tells it. Counted in samples and only nudged by the clock, so that
        // uneven callbacks do not tear the click.
        let times = info.timestamp();
        let lead = times.playback.saturating_duration_since(times.callback);
        let target = (start.elapsed() + lead).as_secs_f64() - frames as f64 / rate;
        let base = base.get_or_insert(target);
        *base += (target - *base) * 0.02;
        let ms = offset.load(Ordering::Relaxed);
        for frame in data.chunks_mut(channels) {
            let value = T::from_sample(sample(*base + frames as f64 / rate, ms));
            frame.iter_mut().for_each(|out| *out = value);
            frames += 1;
        }
    };
    device
        .build_output_stream(config, fill, |_| {}, None)
        .map_err(|e| e.to_string())
}

/// The card and active port of the sink called `sink` in `pactl list sinks`.
fn card_and_port(listing: &str, sink: &str) -> Option<(String, String)> {
    let block = listing.split("Sink #").find(|b| {
        b.lines()
            .any(|l| l.trim().strip_prefix("Name: ") == Some(sink))
    })?;
    let value = |key: &str| block.lines().find_map(|l| l.trim().strip_prefix(key));
    let port = value("Active Port: ")?.to_string();
    let card = match value("device.name = ") {
        Some(name) => name.trim_matches('"').to_string(),
        // alsa_output.NAME.PROFILE belongs to alsa_card.NAME.
        None => sink.rsplit_once('.')?.0.replacen("_output.", "_card.", 1),
    };
    Some((card, port))
}

/// Whether this system has somewhere to put the offset.
pub fn can_apply() -> bool {
    cfg!(target_os = "linux")
}

/// Tells PulseAudio or PipeWire how late the current output is, so that players
/// which follow it move their picture to match. Linux only.
pub fn apply(offset_ms: i32) -> Result<(), String> {
    if !can_apply() || cfg!(test) {
        return Ok(());
    }
    let pactl = |args: &[&str]| -> Result<String, String> {
        let out = Command::new("pactl")
            .args(args)
            // The listing is translated otherwise.
            .env("LC_ALL", "C")
            .output()
            .map_err(|e| format!("pactl: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let sink = pactl(&["get-default-sink"])?;
    let (card, port) = card_and_port(&pactl(&["list", "sinks"])?, sink.trim())
        .ok_or("the output has no adjustable port")?;
    let microseconds = (i64::from(offset_ms) * 1000).to_string();
    // `--`, or a negative number reads as an option.
    pactl(&["--", "set-port-latency-offset", &card, &port, &microseconds]).map(drop)
}

#[cfg(test)]
mod tests {
    // No test creates a `Beat`: it would make a sound.
    use super::*;

    #[test]
    fn the_click_comes_as_much_early_as_the_sound_is_late() {
        let heard = |from: f64, offset| {
            (0..)
                .map(|i| from + f64::from(i) * 0.0005)
                .find(|&t| sample(t, offset) != 0.0)
                .unwrap()
        };
        assert!((heard(0.0, 0) - 0.6).abs() < 0.002);
        assert!((heard(0.0, 100) - 0.5).abs() < 0.002);
        assert!((heard(0.0, -100) - 0.7).abs() < 0.002);
        assert_eq!(marker(0.6), 0.5);
        assert_eq!(sample(0.9, 0), 0.0);
    }

    #[test]
    fn the_output_port_is_found_in_the_listing() {
        let listing = "Sink #1\n\tName: other\n\tActive Port: a\nSink #2\n\
                       \tName: alsa_output.pci-1.hdmi-stereo\n\tActive Port: hdmi-output-0\n";
        assert_eq!(
            card_and_port(listing, "alsa_output.pci-1.hdmi-stereo"),
            Some(("alsa_card.pci-1".to_string(), "hdmi-output-0".to_string()))
        );
        assert_eq!(card_and_port(listing, "missing"), None);
    }
}
