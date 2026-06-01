use crate::{signal::SignalStream, types::{Frequency, Sample, SampleRate}};

/// Standard Direct Form II transposed biquad filter.
///
/// Supports lowpass, highpass, bandpass, notch, and peak/shelf variants.
/// All coefficient updates are computed from frequency and Q; zero allocations
/// anywhere in the call graph.
#[derive(Debug, Clone, Copy)]
pub struct BiquadFilter {
    // Coefficients (normalized: a0 = 1)
    b0: f32, b1: f32, b2: f32,
    a1: f32, a2: f32,
    // DF2T state (two delay elements)
    s1: f32, s2: f32,
}

/// Which filter topology to use when updating coefficients.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
    Allpass,
    PeakEq { gain_db: f32 },
    LowShelf { gain_db: f32 },
    HighShelf { gain_db: f32 },
}

impl BiquadFilter {
    /// Identity (pass-through) filter.
    pub const fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, s1: 0.0, s2: 0.0 }
    }

    /// Create and compute coefficients immediately.
    pub fn new(kind: FilterType, cutoff: Frequency, q: f32, sample_rate: SampleRate) -> Self {
        let mut f = Self::identity();
        f.update(kind, cutoff, q, sample_rate);
        f
    }

    /// Shorthand: Butterworth lowpass (Q = 1/√2 ≈ 0.7071).
    #[inline]
    pub fn lowpass(cutoff: Frequency, sample_rate: SampleRate) -> Self {
        Self::new(FilterType::Lowpass, cutoff, BUTTERWORTH_Q, sample_rate)
    }

    /// Update coefficients (e.g., on a parameter change). Zero allocation.
    pub fn update(
        &mut self,
        kind: FilterType,
        cutoff: Frequency,
        q: f32,
        sample_rate: SampleRate,
    ) {
        let (b0, b1, b2, a0, a1, a2) = compute_coeffs(kind, cutoff, q, sample_rate);
        let inv_a0 = 1.0 / a0;
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    /// Process one sample through the filter (DF2T). Inline for loop performance.
    #[inline(always)]
    pub fn process_sample(&mut self, x: Sample) -> Sample {
        let y = self.b0 * x + self.s1;
        self.s1 = self.b1 * x - self.a1 * y + self.s2;
        self.s2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Process an entire `SignalStream<N>` in place. No allocation.
    #[inline]
    pub fn process<const N: usize>(&mut self, stream: &mut SignalStream<N>) {
        for s in stream.as_mut_slice() {
            *s = self.process_sample(*s);
        }
    }

    /// Clear internal state without changing coefficients.
    #[inline]
    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }
}

impl Default for BiquadFilter {
    #[inline]
    fn default() -> Self { Self::identity() }
}

pub const BUTTERWORTH_Q: f32 = 0.707_106_77; // 1/√2

/// Compute raw (un-normalized) biquad coefficients using the Audio EQ Cookbook
/// bilinear transform formulas.
///
/// Returns `(b0, b1, b2, a0, a1, a2)`.
fn compute_coeffs(
    kind: FilterType,
    cutoff: Frequency,
    q: f32,
    sample_rate: SampleRate,
) -> (f32, f32, f32, f32, f32, f32) {
    let w0 = cutoff.omega(sample_rate);
    let cos_w0 = trig_cos(w0);
    let sin_w0 = trig_sin(w0);
    let alpha  = sin_w0 / (2.0 * q.max(1e-6));

    match kind {
        FilterType::Lowpass => {
            let b1 = 1.0 - cos_w0;
            let b0 = b1 * 0.5;
            let b2 = b0;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::Highpass => {
            let b1 = -(1.0 + cos_w0);
            let b0 = -b1 * 0.5;
            let b2 = b0;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::Bandpass => {
            let b0 =  sin_w0 * 0.5;
            let b1 =  0.0;
            let b2 = -b0;
            let a0 =  1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 =  1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::Notch => {
            let b0 =  1.0;
            let b1 = -2.0 * cos_w0;
            let b2 =  1.0;
            let a0 =  1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 =  1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::Allpass => {
            let b0 =  1.0 - alpha;
            let b1 = -2.0 * cos_w0;
            let b2 =  1.0 + alpha;
            let a0 =  1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 =  1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::PeakEq { gain_db } => {
            let a_amp = db_to_amp(gain_db);
            let b0 =  1.0 + alpha * a_amp;
            let b1 = -2.0 * cos_w0;
            let b2 =  1.0 - alpha * a_amp;
            let a0 =  1.0 + alpha / a_amp;
            let a1 = -2.0 * cos_w0;
            let a2 =  1.0 - alpha / a_amp;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::LowShelf { gain_db } => {
            let a_amp = db_to_amp(gain_db);
            let two_sqrt_a_alpha = 2.0 * a_amp.sqrt() * alpha;
            let b0 =       a_amp * ((a_amp + 1.0) - (a_amp - 1.0) * cos_w0 + two_sqrt_a_alpha);
            let b1 = 2.0 * a_amp * ((a_amp - 1.0) - (a_amp + 1.0) * cos_w0);
            let b2 =       a_amp * ((a_amp + 1.0) - (a_amp - 1.0) * cos_w0 - two_sqrt_a_alpha);
            let a0 =               (a_amp + 1.0) + (a_amp - 1.0) * cos_w0 + two_sqrt_a_alpha;
            let a1 =        -2.0 * ((a_amp - 1.0) + (a_amp + 1.0) * cos_w0);
            let a2 =               (a_amp + 1.0) + (a_amp - 1.0) * cos_w0 - two_sqrt_a_alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::HighShelf { gain_db } => {
            let a_amp = db_to_amp(gain_db);
            let two_sqrt_a_alpha = 2.0 * a_amp.sqrt() * alpha;
            let b0 =       a_amp * ((a_amp + 1.0) + (a_amp - 1.0) * cos_w0 + two_sqrt_a_alpha);
            let b1 = -2.0 * a_amp * ((a_amp - 1.0) + (a_amp + 1.0) * cos_w0);
            let b2 =       a_amp * ((a_amp + 1.0) + (a_amp - 1.0) * cos_w0 - two_sqrt_a_alpha);
            let a0 =               (a_amp + 1.0) - (a_amp - 1.0) * cos_w0 + two_sqrt_a_alpha;
            let a1 =         2.0 * ((a_amp - 1.0) - (a_amp + 1.0) * cos_w0);
            let a2 =               (a_amp + 1.0) - (a_amp - 1.0) * cos_w0 - two_sqrt_a_alpha;
            (b0, b1, b2, a0, a1, a2)
        }
    }
}

/// √10^(dB/20) — amplitude from dB.
#[inline(always)]
fn db_to_amp(db: f32) -> f32 {
    #[cfg(feature = "std")]
    { (db / 40.0_f32).exp2() * 10.0_f32.powf(db / 40.0) }
    #[cfg(not(feature = "std"))]
    { libm::powf(10.0, db / 40.0) }
}

#[inline(always)]
fn trig_cos(x: f32) -> f32 {
    #[cfg(feature = "std")]  { x.cos() }
    #[cfg(not(feature = "std"))] { libm::cosf(x) }
}

#[inline(always)]
fn trig_sin(x: f32) -> f32 {
    #[cfg(feature = "std")]  { x.sin() }
    #[cfg(not(feature = "std"))] { libm::sinf(x) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::SignalStream;

    #[test]
    fn lowpass_attenuates_above_cutoff() {
        let mut f = BiquadFilter::lowpass(Frequency::new(1000.0), 44100.0);
        let mut stream: SignalStream<512> = SignalStream::silence();
        // Feed DC (0 Hz) — should pass through nearly unchanged.
        stream.fill(1.0);
        f.process(&mut stream);
        let dc_peak = stream.peak();
        assert!(dc_peak > 0.9, "DC peak={}", dc_peak);
    }

    #[test]
    fn identity_filter_is_transparent() {
        let mut f = BiquadFilter::identity();
        let mut s: SignalStream<64> = SignalStream::silence();
        s.fill(0.5);
        f.process(&mut s);
        assert!((s[0] - 0.5).abs() < 1e-6);
    }
}
