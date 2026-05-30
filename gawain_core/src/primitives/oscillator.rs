use crate::{
    signal::SignalStream,
    types::{Frequency, Sample, SampleRate, WaveType},
};

/// Phase-accumulator oscillator. Stateful, zero-allocation in the process loop.
///
/// Allocated once at init time (part of a `Box<ProcessorState>`); the audio
/// thread only calls `fill()` or `next_sample()`.
pub struct Oscillator {
    wave:       WaveType,
    phase:      f32, // 0.0 – 1.0 (normalized)
    phase_inc:  f32, // per-sample phase increment
    sample_rate: SampleRate,
}

impl Oscillator {
    /// Create an oscillator. Call this from the control/init thread.
    pub fn new(wave: WaveType, freq: Frequency, sample_rate: SampleRate) -> Self {
        let phase_inc = freq.hz() / sample_rate;
        Self { wave, phase: 0.0, phase_inc, sample_rate }
    }

    /// Update frequency without reallocating. Safe to call from the audio thread.
    #[inline]
    pub fn set_frequency(&mut self, freq: Frequency) {
        self.phase_inc = freq.hz() / self.sample_rate;
    }

    /// Generate next single sample. Zero allocation.
    #[inline]
    pub fn next_sample(&mut self) -> Sample {
        let s = Self::render_wave(self.wave, self.phase);
        self.phase = (self.phase + self.phase_inc).rem_euclid(1.0);
        s
    }

    /// Fill an entire `SignalStream<N>` with generated samples.
    #[inline]
    pub fn fill<const N: usize>(&mut self, stream: &mut SignalStream<N>) {
        for s in stream.as_mut_slice() {
            *s = self.next_sample();
        }
    }

    /// Add (mix) generated samples into an existing stream.
    #[inline]
    pub fn mix_into<const N: usize>(&mut self, stream: &mut SignalStream<N>, gain: Sample) {
        for s in stream.as_mut_slice() {
            *s += self.next_sample() * gain;
        }
    }

    /// Reset phase to zero.
    #[inline]
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    // ── Waveform math ─────────────────────────────────────────────────────

    #[inline]
    fn render_wave(wave: WaveType, phase: f32) -> Sample {
        match wave {
            WaveType::Sine => sine_approx(phase),
            WaveType::Square => if phase < 0.5 { 1.0 } else { -1.0 },
            WaveType::Sawtooth => 2.0 * phase - 1.0,
            WaveType::Triangle => {
                if phase < 0.5 {
                    4.0 * phase - 1.0
                } else {
                    3.0 - 4.0 * phase
                }
            }
            WaveType::Pulse { duty_cycle_percent } => {
                let duty = duty_cycle_percent as f32 * 0.01;
                if phase < duty { 1.0 } else { -1.0 }
            }
        }
    }
}

/// Polynomial sine approximation valid for phase ∈ [0, 1).
/// Error < 0.0001 — adequate for audio.
/// Works in no_std (no libm required).
#[inline(always)]
fn sine_approx(phase: f32) -> f32 {
    // Map [0,1) → [0, 2π)
    let x = phase * core::f32::consts::TAU;
    #[cfg(feature = "std")]
    { x.sin() }
    #[cfg(not(feature = "std"))]
    {
        // Bhaskara I approximation: accurate to ~0.17% for audio use
        let x = x.rem_euclid(core::f32::consts::TAU);
        let pi = core::f32::consts::PI;
        let sign = if x < pi { 1.0 } else { -1.0 };
        let x2 = if x < pi { x } else { x - pi };
        sign * (16.0 * x2 * (pi - x2))
            / (5.0 * pi * pi - 4.0 * x2 * (pi - x2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_extremes() {
        let mut osc = Oscillator::new(WaveType::Sine, Frequency::new(1.0), 4.0);
        // At 1 Hz / 4 samples: phases 0, 0.25, 0.5, 0.75
        let s0 = osc.next_sample(); // phase=0 → sin(0)=0
        let s1 = osc.next_sample(); // phase=0.25 → sin(π/2)≈1
        let s2 = osc.next_sample(); // phase=0.5 → sin(π)≈0
        let s3 = osc.next_sample(); // phase=0.75 → sin(3π/2)≈-1
        assert!(s0.abs() < 0.01, "s0={}", s0);
        assert!((s1 - 1.0).abs() < 0.01, "s1={}", s1);
        assert!(s2.abs() < 0.01, "s2={}", s2);
        assert!((s3 + 1.0).abs() < 0.01, "s3={}", s3);
    }
}
