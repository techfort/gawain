use crate::types::Sample;

/// A fixed-size block of audio samples, stack-allocated.
///
/// `N` is the block size (typically 64, 128, 256, or 512). Using const
/// generics means the compiler knows the size at compile time and can
/// emit vectorized loops with no bounds checks.
#[derive(Clone)]
#[repr(C, align(64))] // cache-line-aligned for SIMD loads
pub struct SignalStream<const N: usize> {
    pub(crate) samples: [Sample; N],
}

impl<const N: usize> SignalStream<N> {
    /// Construct a silent (zero) stream.
    #[inline]
    pub const fn silence() -> Self {
        Self { samples: [0.0; N] }
    }

    /// Wrap a raw sample array.
    #[inline(always)]
    pub const fn from_samples(samples: [Sample; N]) -> Self {
        Self { samples }
    }

    /// Direct access to the underlying samples slice.
    #[inline(always)]
    pub fn as_slice(&self) -> &[Sample] {
        &self.samples
    }

    #[inline(always)]
    pub fn as_mut_slice(&mut self) -> &mut [Sample] {
        &mut self.samples
    }

    #[inline(always)]
    pub const fn len(&self) -> usize {
        N
    }

    /// Multiply every sample by `gain` in-place. No allocation.
    #[inline]
    pub fn apply_gain(&mut self, gain: Sample) {
        for s in &mut self.samples {
            *s *= gain;
        }
    }

    /// Add `other` into self, sample by sample (wet/dry mix utility).
    #[inline]
    pub fn mix_add(&mut self, other: &Self) {
        for (a, b) in self.samples.iter_mut().zip(other.samples.iter()) {
            *a += b;
        }
    }

    /// Linear interpolation mix: self = self * (1 - t) + other * t.
    #[inline]
    pub fn lerp_mix(&mut self, other: &Self, t: Sample) {
        let dry = 1.0 - t;
        for (a, b) in self.samples.iter_mut().zip(other.samples.iter()) {
            *a = *a * dry + b * t;
        }
    }

    /// Clamp all samples to [-1, 1] (soft limiting guard rail).
    #[inline]
    pub fn hard_clip(&mut self) {
        for s in &mut self.samples {
            *s = s.clamp(-1.0, 1.0);
        }
    }

    /// Peak amplitude across the block.
    #[inline]
    pub fn peak(&self) -> Sample {
        self.samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()))
    }

    /// RMS of the block.
    #[inline]
    pub fn rms(&self) -> Sample {
        let sum_sq: f32 = self.samples.iter().map(|&s| s * s).sum();
        (sum_sq / N as f32).sqrt()
    }

    /// Fill with a constant value.
    #[inline]
    pub fn fill(&mut self, value: Sample) {
        self.samples.fill(value);
    }

    /// Zero the buffer.
    #[inline]
    pub fn zero(&mut self) {
        self.fill(0.0);
    }
}

impl<const N: usize> Default for SignalStream<N> {
    #[inline]
    fn default() -> Self {
        Self::silence()
    }
}

impl<const N: usize> core::ops::Index<usize> for SignalStream<N> {
    type Output = Sample;
    #[inline(always)]
    fn index(&self, i: usize) -> &Self::Output {
        &self.samples[i]
    }
}

impl<const N: usize> core::ops::IndexMut<usize> for SignalStream<N> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut Self::Output {
        &mut self.samples[i]
    }
}

/// Stereo pair of fixed-size signal streams.
pub struct StereoStream<const N: usize> {
    pub left:  SignalStream<N>,
    pub right: SignalStream<N>,
}

impl<const N: usize> StereoStream<N> {
    #[inline]
    pub const fn silence() -> Self {
        Self {
            left:  SignalStream::silence(),
            right: SignalStream::silence(),
        }
    }

    /// Mid/side encode in place.
    #[inline]
    pub fn to_mid_side(&mut self) {
        for i in 0..N {
            let m = (self.left.samples[i] + self.right.samples[i]) * 0.5;
            let s = (self.left.samples[i] - self.right.samples[i]) * 0.5;
            self.left.samples[i]  = m;
            self.right.samples[i] = s;
        }
    }

    /// Mid/side decode in place (inverse of `to_mid_side`).
    #[inline]
    pub fn from_mid_side(&mut self) {
        for i in 0..N {
            let l = self.left.samples[i]  + self.right.samples[i];
            let r = self.left.samples[i]  - self.right.samples[i];
            self.left.samples[i]  = l;
            self.right.samples[i] = r;
        }
    }
}

impl<const N: usize> Default for StereoStream<N> {
    fn default() -> Self { Self::silence() }
}
