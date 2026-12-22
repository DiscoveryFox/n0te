//! The little sounds a design may give the chrome (core [`crate::look::Sounds`]): a tap, a
//! switch turned, something "gemerkt". They are made here, by code, when first needed (no
//! recordings: nothing to license), the same on every device. The apps play them only when the
//! person turned "Töne" on (Einstellungen › Design); otherwise n0te stays silent.

use crate::look::Sounds;

/// Samples per second.
pub const RATE: u32 = 22_050;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// A button or a menu row.
    Tap,
    /// A switch or a choice.
    Toggle,
    /// Something kept ("Gemerkt", "Gesichert").
    Saved,
}

impl Cue {
    pub fn id(self) -> &'static str {
        match self {
            Cue::Tap => "tap",
            Cue::Toggle => "toggle",
            Cue::Saved => "saved",
        }
    }

    pub fn parse(id: &str) -> Option<Cue> {
        Some(match id {
            "tap" => Cue::Tap,
            "toggle" => Cue::Toggle,
            "saved" => Cue::Saved,
            _ => return None,
        })
    }
}

/// How loud the loudest sample gets (of 1): small sounds, never startling.
const PEAK: f32 = 0.32;

struct Synth {
    out: Vec<f32>,
    noise: u32,
}

impl Synth {
    fn new(seconds: f32) -> Synth {
        Synth { out: vec![0.0; (seconds * RATE as f32) as usize], noise: 0x1234_5678 }
    }

    fn rand(&mut self) -> f32 {
        // xorshift: the same noise every time.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// A tone from `at` s for `len` s gliding from `f0` to `f1` Hz: `wave` 0 sine, 1 square;
    /// a 3 ms attack, then an exponential decay with time constant `decay` s.
    #[allow(clippy::too_many_arguments)]
    fn tone(&mut self, at: f32, len: f32, f0: f32, f1: f32, amp: f32, decay: f32, square: bool) {
        let start = (at * RATE as f32) as usize;
        let n = (len * RATE as f32) as usize;
        let mut phase = 0.0_f32;
        for i in 0..n {
            let Some(s) = self.out.get_mut(start + i) else { break };
            let t = i as f32 / RATE as f32;
            let f = f0 + (f1 - f0) * (i as f32 / n as f32);
            phase += f / RATE as f32;
            let v = if square { if phase.fract() < 0.5 { 0.6 } else { -0.6 } } else { (phase * std::f32::consts::TAU).sin() };
            let env = (t / 0.003).min(1.0) * (-t / decay).exp() * (1.0 - i as f32 / n as f32).min(1.0).powf(0.3);
            *s += v * amp * env;
        }
    }

    /// Noise from `at` s for `len` s, smoothed by a one-pole filter (`smooth` 0 … 0.99: higher is
    /// duller), its loudness rising and falling as a hump (`hump`) or falling at once.
    fn noise(&mut self, at: f32, len: f32, amp: f32, smooth: f32, hump: bool) {
        let start = (at * RATE as f32) as usize;
        let n = (len * RATE as f32) as usize;
        let mut low = 0.0_f32;
        for i in 0..n {
            let r = self.rand();
            low = low * smooth + r * (1.0 - smooth);
            let x = i as f32 / n as f32;
            let env = if hump { (x * std::f32::consts::PI).sin().powf(1.5) } else { (1.0 - x).powi(3) };
            if let Some(s) = self.out.get_mut(start + i) {
                *s += low * amp * env * if smooth > 0.5 { 3.0 } else { 1.0 };
            }
        }
    }

    fn done(self) -> Vec<i16> {
        let max = self.out.iter().fold(0.0_f32, |m, v| m.max(v.abs())).max(1e-6);
        let k = PEAK / max;
        self.out.iter().map(|v| (v * k * i16::MAX as f32) as i16).collect()
    }
}

/// The sound of `cue` in the kind `sounds` as mono 16-bit samples at [`RATE`] (none: empty).
pub fn pcm(sounds: Sounds, cue: Cue) -> Vec<i16> {
    let mut s;
    match (sounds, cue) {
        (Sounds::None, _) => return Vec::new(),
        // Soft: round sine blips, a small chime when something is kept.
        (Sounds::Soft, Cue::Tap) => {
            s = Synth::new(0.09);
            s.tone(0.0, 0.09, 880.0, 700.0, 1.0, 0.025, false);
        }
        (Sounds::Soft, Cue::Toggle) => {
            s = Synth::new(0.12);
            s.tone(0.0, 0.06, 660.0, 660.0, 1.0, 0.02, false);
            s.tone(0.05, 0.07, 990.0, 990.0, 0.9, 0.025, false);
        }
        (Sounds::Soft, Cue::Saved) => {
            s = Synth::new(0.42);
            for (i, f) in [1046.5, 1318.5, 1568.0].iter().enumerate() {
                s.tone(i as f32 * 0.07, 0.3, *f, *f, 0.8, 0.09, false);
                s.tone(i as f32 * 0.07, 0.3, f * 2.0, f * 2.0, 0.15, 0.05, false);
            }
        }
        // Click: a dry tick, two for a switch.
        (Sounds::Click, Cue::Tap) => {
            s = Synth::new(0.04);
            s.noise(0.0, 0.006, 0.8, 0.0, false);
            s.tone(0.0, 0.03, 2200.0, 1800.0, 0.5, 0.006, false);
        }
        (Sounds::Click, Cue::Toggle) => {
            s = Synth::new(0.09);
            s.noise(0.0, 0.006, 0.7, 0.0, false);
            s.tone(0.0, 0.03, 1800.0, 1500.0, 0.4, 0.006, false);
            s.noise(0.05, 0.006, 0.8, 0.0, false);
            s.tone(0.05, 0.03, 2600.0, 2200.0, 0.5, 0.006, false);
        }
        (Sounds::Click, Cue::Saved) => {
            s = Synth::new(0.2);
            s.noise(0.0, 0.006, 0.8, 0.0, false);
            s.tone(0.03, 0.16, 1500.0, 1500.0, 0.6, 0.05, false);
        }
        // Retro: square waves, a coin for "gemerkt".
        (Sounds::Retro, Cue::Tap) => {
            s = Synth::new(0.05);
            s.tone(0.0, 0.05, 1200.0, 1200.0, 0.7, 0.03, true);
        }
        (Sounds::Retro, Cue::Toggle) => {
            s = Synth::new(0.1);
            s.tone(0.0, 0.1, 600.0, 1400.0, 0.7, 0.06, true);
        }
        (Sounds::Retro, Cue::Saved) => {
            s = Synth::new(0.3);
            s.tone(0.0, 0.07, 987.8, 987.8, 0.7, 0.5, true);
            s.tone(0.07, 0.23, 1318.5, 1318.5, 0.7, 0.12, true);
        }
        // Paper: a soft rustle.
        (Sounds::Paper, Cue::Tap) => {
            s = Synth::new(0.06);
            s.noise(0.0, 0.06, 0.7, 0.6, true);
        }
        (Sounds::Paper, Cue::Toggle) => {
            s = Synth::new(0.11);
            s.noise(0.0, 0.11, 0.8, 0.5, true);
        }
        (Sounds::Paper, Cue::Saved) => {
            s = Synth::new(0.26);
            s.noise(0.0, 0.14, 0.8, 0.55, true);
            s.noise(0.1, 0.16, 0.6, 0.7, true);
        }
    }
    s.done()
}

/// Samples as a WAV file (16-bit mono at [`RATE`]): what the laptop hands its sound player.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for v in samples {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_makes_short_quiet_sounds_and_none_makes_nothing() {
        for kind in [Sounds::Soft, Sounds::Click, Sounds::Retro, Sounds::Paper] {
            for cue in [Cue::Tap, Cue::Toggle, Cue::Saved] {
                let p = pcm(kind, cue);
                let secs = p.len() as f32 / RATE as f32;
                assert!(secs > 0.02 && secs <= 0.45, "{kind:?} {cue:?}: {secs} s");
                let peak = p.iter().map(|v| v.unsigned_abs()).max().unwrap() as f32 / i16::MAX as f32;
                assert!((0.2..=0.33).contains(&peak), "{kind:?} {cue:?}: peak {peak}");
                assert_eq!(p, pcm(kind, cue), "the same every time");
            }
            assert!(pcm(kind, Cue::Saved).len() > pcm(kind, Cue::Tap).len(), "a kept thing sounds longer than a tap");
        }
        assert!(pcm(Sounds::None, Cue::Saved).is_empty());
        assert_eq!(Cue::parse(Cue::Toggle.id()), Some(Cue::Toggle));
    }

    #[test]
    fn a_wav_is_a_wav() {
        let w = wav(&[0, 1000, -1000]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(w.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes([w[24], w[25], w[26], w[27]]), RATE);
    }
}
