//! The equalizer: a PipeWire filter that Rusty TV runs itself and makes the
//! default output while it is on. Linux only.

use serde::{Deserialize, Serialize};
use std::process::{Child, Command, Stdio};

/// Centre frequencies of the bands.
pub const BANDS: [u32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// Gain of a band, in dB either way.
pub const LIMIT: f32 = 15.0;
/// The level before the bands may only go down, to leave them room.
pub const PREAMP_MIN: f32 = -18.0;

const NODE: &str = "rusty_tv_eq";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Level before the bands, in dB.
    pub preamp: f32,
    pub gains: [f32; 10],
    /// The output the filtered sound goes to; empty until first switched on.
    pub output: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            on: false,
            preamp: -9.0,
            gains: [-2.0, -2.0, 0.8, 5.7, 2.8, 5.4, 8.9, 11.8, 14.0, 10.2],
            output: String::new(),
        }
    }
}

pub fn can_apply() -> bool {
    cfg!(target_os = "linux")
}

/// A complete PipeWire configuration that runs only the filter.
fn config_text(settings: &Settings) -> String {
    let linear = 10f32.powf(settings.preamp / 20.0);
    let mut nodes = format!(
        "{{ type = builtin name = pre label = mixer control = {{ \"Gain 1\" = {linear:.4} }} }}\n"
    );
    let mut links = String::new();
    let mut from = "pre".to_string();
    for (i, (freq, gain)) in BANDS.iter().zip(settings.gains).enumerate() {
        nodes += &format!(
            "{{ type = builtin name = b{i} label = bq_peaking control = {{ \"Freq\" = {freq} \"Q\" = 1.41 \"Gain\" = {gain:.1} }} }}\n"
        );
        links += &format!("{{ output = \"{from}:Out\" input = \"b{i}:In\" }}\n");
        from = format!("b{i}");
    }
    // Only characters that a device name can have: the rest of the file is code.
    let output: String = settings
        .output
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "._-:".contains(*c))
        .collect();
    format!(
        r#"context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.* = support/libspa-support
}}
context.modules = [
  {{ name = libpipewire-module-rt args = {{ }} flags = [ ifexists nofail ] }}
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {{ name = libpipewire-module-filter-chain
    args = {{
      node.description = "Rusty TV equalizer"
      media.name = "Rusty TV equalizer"
      filter.graph = {{
        nodes = [
{nodes}        ]
        links = [
{links}        ]
        inputs = [ "pre:In 1" ]
        outputs = [ "{from}:Out" ]
      }}
      audio.channels = 2
      audio.position = [ FL FR ]
      capture.props = {{ node.name = "{NODE}" media.class = Audio/Sink }}
      playback.props = {{ node.name = "{NODE}.out" node.passive = true target.object = "{output}" }}
    }}
  }}
]
"#
    )
}

/// The `node.name` of the current default output, unless that is the filter itself.
pub fn default_output() -> Option<String> {
    let out = Command::new("wpctl")
        .args(["inspect", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("node.name ="))?;
    let name = line.split('"').nth(1)?;
    (name != NODE).then(|| name.to_string())
}

/// By name, so it also holds for a sink that is only just appearing.
fn make_default(node: &str) {
    let value = format!("{{ \"name\": \"{node}\" }}");
    let _ = Command::new("pw-metadata")
        .args([
            "0",
            "default.configured.audio.sink",
            &value,
            "Spa:String:JSON",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The running filter; stopped when dropped.
#[derive(Default)]
pub struct Filter(Option<Child>);

impl Filter {
    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Starts, restarts or removes the filter to match `settings`.
    pub fn apply(&mut self, settings: &Settings) -> std::io::Result<()> {
        if !can_apply() || crate::model::demo() {
            return Ok(());
        }
        let was_running = self.0.is_some();
        self.stop();
        let path = crate::model::data_dir().join("eq.conf");
        // A copy left over from a session that was cut off.
        let _ = Command::new("pkill")
            .args(["-f", "rusty-tv/eq\\.conf"])
            .status();
        if !settings.on {
            if was_running && !settings.output.is_empty() {
                make_default(&settings.output);
            }
            return Ok(());
        }
        std::fs::write(&path, config_text(settings))?;
        let child = Command::new("pipewire")
            .arg("-c")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.0 = Some(child);
        make_default(NODE);
        Ok(())
    }
}

impl Drop for Filter {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_band_is_chained_and_names_cannot_inject() {
        let text = config_text(&Settings {
            output: "alsa_output.hdmi\" }] evil".to_string(),
            ..Settings::default()
        });
        assert_eq!(text.matches("label = bq_peaking").count(), 10);
        assert!(text.contains("outputs = [ \"b9:Out\" ]"));
        assert!(text.contains("\"Gain 1\" = 0.3548"));
        assert!(text.contains("target.object = \"alsa_output.hdmievil\""));
    }
}
