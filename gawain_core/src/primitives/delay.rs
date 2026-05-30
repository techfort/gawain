use crate::{signal::SignalStream, types::{Duration, Percentage, Sample, SampleRate}};

/// Fixed-capacity circular delay line, stack/Box-allocated at init time.
///
/// `MAX_SAMPLES` sets the hard upper bound. For 2 s at 96 kHz: 192 000.
/// Box this struct — at `4 * MAX_SAMPLES` bytes it is too large for the stack.
///
/// The audio thread only calls `process()` or `tick()` — no allocation.
pub struct DelayLine<const MAX_SAMPLES: usize> {
    buffer:    [Sample; MAX_SAMPLES],
    write_pos: usize,
    delay:     usize, // current read offset (samples)
}

impl<const MAX_SAMPLES: usize> DelayLine<MAX_SAMPLES> {
    /// Construct zeroed. Must be boxed for large `MAX_SAMPLES`.
    pub fn new() -> Self {
        Self {
            buffer:    [0.0; MAX_SAMPLES],
            write_pos: 0,
            delay:     MAX_SAMPLES / 2, // sensible default
        }
    }

    /// Set the delay in samples. Clamped to `[0, MAX_SAMPLES - 1]`.
    #[inline]
    pub fn set_delay_samples(&mut self, samples: usize) {
        self.delay = samples.min(MAX_SAMPLES - 1);
    }

    /// Set the delay from a `Duration` and `SampleRate`. No allocation.
    #[inline]
    pub fn set_delay(&mut self, time: Duration, sample_rate: SampleRate) {
        self.set_delay_samples(time.to_samples(sample_rate));
    }

    /// Tick: write one sample in, read one delayed sample out.
    /// Returns the delayed sample before overwriting.
    #[inline(always)]
    pub fn tick(&mut self, input: Sample) -> Sample {
        let read_pos = self.read_pos();
        let delayed  = self.buffer[read_pos];
        self.buffer[self.write_pos] = input;
        self.write_pos = self.wrap(self.write_pos + 1);
        delayed
    }

    /// Process an entire block with delay + feedback in place.
    ///
    /// `stream` is modified: each sample becomes `(input + delayed * feedback)`.
    #[inline]
    pub fn process<const N: usize>(
        &mut self,
        stream:   &mut SignalStream<N>,
        feedback: Percentage,
    ) {
        let fb = feedback.value();
        for s in stream.as_mut_slice() {
            let read_pos = self.read_pos();
            let delayed  = self.buffer[read_pos];
            let wet      = *s + delayed * fb;
            self.buffer[self.write_pos] = wet;
            self.write_pos = self.wrap(self.write_pos + 1);
            *s = wet;
        }
    }

    /// Read the current delayed sample without advancing.
    #[inline(always)]
    pub fn peek(&self) -> Sample {
        self.buffer[self.read_pos()]
    }

    /// Zero the entire buffer.
    #[inline]
    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_pos = 0;
    }

    /// Linear interpolation for fractional delay (sub-sample accuracy).
    ///
    /// `frac_delay` — the fractional offset, in samples.
    #[inline]
    pub fn read_interpolated(&self, frac_delay: f32) -> Sample {
        let d = frac_delay.max(0.0);
        let d_floor = d as usize;
        let frac    = d - d_floor as f32;

        let s0 = self.buffer[self.wrapped_read(d_floor)];
        let s1 = self.buffer[self.wrapped_read(d_floor + 1)];
        s0 * (1.0 - frac) + s1 * frac
    }

    // ── internals ─────────────────────────────────────────────────────────

    #[inline(always)]
    fn read_pos(&self) -> usize {
        self.wrapped_read(self.delay)
    }

    #[inline(always)]
    fn wrapped_read(&self, offset: usize) -> usize {
        let back = offset % MAX_SAMPLES;
        if self.write_pos >= back {
            self.write_pos - back
        } else {
            MAX_SAMPLES + self.write_pos - back
        }
    }

    #[inline(always)]
    fn wrap(&self, pos: usize) -> usize {
        if pos >= MAX_SAMPLES { 0 } else { pos }
    }
}

impl<const MAX_SAMPLES: usize> Default for DelayLine<MAX_SAMPLES> {
    fn default() -> Self { Self::new() }
}

// ── Convenience wrapper for stereo delay pairs ────────────────────────────────

pub struct StereoDelayLine<const MAX_SAMPLES: usize> {
    pub left:  DelayLine<MAX_SAMPLES>,
    pub right: DelayLine<MAX_SAMPLES>,
}

impl<const MAX_SAMPLES: usize> StereoDelayLine<MAX_SAMPLES> {
    pub fn new() -> Self {
        Self {
            left:  DelayLine::new(),
            right: DelayLine::new(),
        }
    }

    /// Set delay for both channels from the same `Duration`.
    #[inline]
    pub fn set_delay_both(&mut self, time: Duration, sample_rate: SampleRate) {
        self.left.set_delay(time, sample_rate);
        self.right.set_delay(time, sample_rate);
    }

    /// Reset both channels.
    #[inline]
    pub fn reset(&mut self) {
        self.left.reset();
        self.right.reset();
    }
}

impl<const MAX_SAMPLES: usize> Default for StereoDelayLine<MAX_SAMPLES> {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_line_passes_after_n_samples() {
        let mut dl: DelayLine<16> = DelayLine::new();
        dl.set_delay_samples(4);

        // Push 1.0 into the delay.
        let out0 = dl.tick(1.0);

        // Next 3 ticks should return 0 (the pre-filled silence).
        for _ in 0..3 {
            dl.tick(0.0);
        }

        // 4th tick out should be the 1.0 we put in.
        let out4 = dl.tick(0.0);
        assert_eq!(out4, 1.0, "Expected 1.0 after 4 samples delay, got {}", out4);
        let _ = out0; // suppress unused warning
    }
}
