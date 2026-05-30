use core::fmt;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Raw audio sample — f32 for universal DAW compatibility.
pub type Sample = f32;

/// Sample rate in Hz (e.g. 44100.0, 48000.0, 96000.0).
pub type SampleRate = f32;

// ── Frequency ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(transparent)]
pub struct Frequency(pub f32);

impl Frequency {
    pub const fn new(hz: f32) -> Self { Self(hz) }
    #[inline(always)] pub fn hz(self) -> f32 { self.0 }

    /// Angular frequency per sample (radians/sample) for a given sample rate.
    #[inline]
    pub fn omega(self, sample_rate: SampleRate) -> f32 {
        2.0 * core::f32::consts::PI * self.0 / sample_rate
    }

    /// Convert to period in samples.
    #[inline]
    pub fn period_samples(self, sample_rate: SampleRate) -> f32 {
        sample_rate / self.0
    }
}

impl fmt::Display for Frequency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2} Hz", self.0)
    }
}

// ── Duration ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(transparent)]
pub struct Duration(pub f32); // stored in milliseconds

impl Duration {
    pub const fn from_ms(ms: f32) -> Self { Self(ms) }
    pub const fn from_secs(s: f32) -> Self { Self(s * 1000.0) }

    #[inline(always)] pub fn ms(self) -> f32 { self.0 }
    #[inline(always)] pub fn secs(self) -> f32 { self.0 / 1000.0 }

    /// Convert to a sample offset (truncated). Zero-allocating.
    #[inline]
    pub fn to_samples(self, sample_rate: SampleRate) -> usize {
        ((self.0 * 0.001) * sample_rate) as usize
    }
}

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} ms", self.0)
    }
}

// ── Percentage ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(transparent)]
pub struct Percentage(pub f32); // 0.0 – 1.0

impl Percentage {
    /// Clamps to [0, 1].
    #[inline]
    pub fn new(v: f32) -> Self {
        Self(if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v })
    }

    #[inline(always)] pub fn value(self) -> f32 { self.0 }

    /// Returns 0–100 representation.
    #[inline(always)] pub fn percent(self) -> f32 { self.0 * 100.0 }
}

impl fmt::Display for Percentage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1}%", self.percent())
    }
}

// ── Decibels ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[repr(transparent)]
pub struct Decibels(pub f32);

impl Decibels {
    pub const MINUS_INF: Self = Self(f32::NEG_INFINITY);

    #[inline]
    pub fn to_linear(self) -> f32 {
        if self.0 <= -144.0 { 0.0 } else { libm_powf(10.0, self.0 / 20.0) }
    }

    #[inline]
    pub fn from_linear(linear: f32) -> Self {
        if linear <= 0.0 {
            Self::MINUS_INF
        } else {
            Self(20.0 * libm_log10f(linear))
        }
    }
}

// Minimal libm-style approximations that work in no_std.
// In std builds these simply forward to f32::ln / f32::powf.
#[inline(always)]
fn libm_powf(base: f32, exp: f32) -> f32 {
    #[cfg(feature = "std")]
    { base.powf(exp) }
    #[cfg(not(feature = "std"))]
    { libm::powf(base, exp) }
}

#[inline(always)]
fn libm_log10f(x: f32) -> f32 {
    #[cfg(feature = "std")]
    { x.log10() }
    #[cfg(not(feature = "std"))]
    { libm::log10f(x) }
}

// ── WaveType ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum WaveType {
    Sine,
    Square,
    Sawtooth,
    Triangle,
    Pulse { duty_cycle_percent: u8 },
}

// ── AudioUnit (DSL tag, compile-time only) ───────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioUnit {
    Hz,
    Ms,
    Seconds,
    Percent,
    Db,
    Samples,
    Dimensionless,
}
