//! The sound of the fireplace, the rain and the waterfall, made from noise.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// Ids of the three tiles are `web:` and this, their address is the same after `ambient:`.
const SCENES: [(Scene, &str, &str); 3] = [
    (Scene::Fire, "fire", "Fireplace"),
    (Scene::Rain, "rain", "Rain"),
    (Scene::Waterfall, "waterfall", "Waterfall"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Fire,
    Rain,
    Waterfall,
}

impl Scene {
    pub fn all() -> impl Iterator<Item = (Scene, &'static str, &'static str)> {
        SCENES.into_iter()
    }

    pub fn from_key(key: &str) -> Option<Scene> {
        SCENES.iter().find(|s| s.1 == key).map(|s| s.0)
    }

    pub fn name(self) -> &'static str {
        SCENES[self as usize].2
    }

    pub fn next(self, forward: bool) -> Scene {
        let step = if forward { 1 } else { SCENES.len() - 1 };
        SCENES[(self as usize + step) % SCENES.len()].0
    }
}

/// Endless sound, one sample at a time.
struct Voice {
    rate: f32,
    seed: u32,
    low: f32,
    deep: f32,
    soft: f32,
    /// What is left of the last crackle or drop.
    burst: f32,
    burst_fade: f32,
    pitch: f32,
    phase: f32,
    time: f32,
    volume: f32,
}

impl Voice {
    fn new(rate: f32) -> Self {
        Voice {
            rate,
            seed: 0x1234_5678,
            low: 0.0,
            deep: 0.0,
            soft: 0.0,
            burst: 0.0,
            burst_fade: 0.0,
            pitch: 0.0,
            phase: 0.0,
            time: 0.0,
            volume: 0.0,
        }
    }

    /// Uniform from 0 to 1.
    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    /// A one-pole low pass at `hz`.
    fn pole(&self, hz: f32) -> f32 {
        1.0 - (-std::f32::consts::TAU * hz / self.rate).exp()
    }

    fn sample(&mut self, scene: Scene) -> f32 {
        let white = self.chance() * 2.0 - 1.0;
        let (a, b, c) = (self.pole(500.0), self.pole(90.0), self.pole(3500.0));
        self.low += a * (white - self.low);
        self.deep += b * (white - self.deep);
        self.soft += c * (white - self.soft);
        self.time += 1.0 / self.rate;
        // Fades in over a second, so it never starts with a bang.
        self.volume = (self.volume + 1.0 / self.rate).min(1.0);
        let slow = (self.time * 0.7).sin() * (self.time * 0.23).sin();

        let value = match scene {
            Scene::Fire => {
                // Crackles: short bursts of noise, mostly small, a few loud.
                if self.chance() < 9.0 / self.rate {
                    let size = self.chance().powi(3);
                    self.burst = 0.08 + 0.5 * size;
                    let ms = 1.0 + 14.0 * size;
                    self.burst_fade = (-1000.0 / (ms * self.rate)).exp();
                }
                self.burst *= self.burst_fade;
                self.deep * (1.6 + 0.4 * slow) + self.burst * (white - self.low)
            }
            Scene::Rain => {
                // Single drops above the hiss: tiny falling tones.
                if self.chance() < 14.0 / self.rate {
                    self.burst = 0.03 + 0.09 * self.chance().powi(2);
                    self.pitch = 1200.0 + 2600.0 * self.chance();
                    self.burst_fade = (-1000.0 / (6.0 * self.rate)).exp();
                }
                self.burst *= self.burst_fade;
                self.phase = (self.phase + self.pitch / self.rate).fract();
                self.pitch *= 0.9995;
                (self.soft - self.low) * (0.3 + 0.04 * slow)
                    + self.low * 0.12
                    + self.burst * (self.phase * std::f32::consts::TAU).sin()
            }
            Scene::Waterfall => {
                (self.low * 0.75 + self.deep * 1.3) * (0.85 + 0.1 * slow) + self.soft * 0.12
            }
        };
        (value * self.volume).clamp(-0.9, 0.9)
    }
}

/// Plays until dropped.
pub struct Sound {
    scene: Arc<AtomicU8>,
    _stream: cpal::Stream,
}

impl Sound {
    pub fn set(&self, scene: Scene) {
        self.scene.store(scene as u8, Ordering::Relaxed);
    }

    pub fn start(scene: Scene) -> Result<Self, String> {
        use cpal::SampleFormat;

        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no audio output")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let shared = Arc::new(AtomicU8::new(scene as u8));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, shared.clone()),
            SampleFormat::I16 => stream::<i16>(&device, config, shared.clone()),
            SampleFormat::I32 => stream::<i32>(&device, config, shared.clone()),
            SampleFormat::U16 => stream::<u16>(&device, config, shared.clone()),
            other => return Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Sound {
            scene: shared,
            _stream: stream,
        })
    }
}

fn stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    scene: Arc<AtomicU8>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let mut voice = Voice::new(config.sample_rate as f32);
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let index = usize::from(scene.load(Ordering::Relaxed)) % SCENES.len();
        for frame in data.chunks_mut(channels) {
            let value = T::from_sample(voice.sample(SCENES[index].0));
            frame.iter_mut().for_each(|out| *out = value);
        }
    };
    device
        .build_output_stream(config, fill, |_| {}, None)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_is_audible_and_never_clips() {
        for (scene, key, _) in Scene::all() {
            assert_eq!(Scene::from_key(key), Some(scene));
            let mut voice = Voice::new(48_000.0);
            let samples: Vec<f32> = (0..48_000 * 5).map(|_| voice.sample(scene)).collect();
            let loud = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            println!("{key}: rms {loud:.3} peak {peak:.3}");
            assert!((0.02..0.35).contains(&loud), "{key}: rms {loud}");
            assert!(peak < 0.9, "{key}: peak {peak}");
        }
    }

    #[test]
    fn left_and_right_go_round() {
        assert_eq!(Scene::Fire.next(false), Scene::Waterfall);
        assert_eq!(Scene::Waterfall.next(true), Scene::Fire);
        assert_eq!(Scene::Rain.name(), "Rain");
    }
}
