use crate::types::SampleRate;

/// Immutable snapshot passed to every `process` call.
/// Lives on the stack — no heap involvement.
#[derive(Debug, Clone, Copy)]
pub struct ProcessContext {
    pub sample_rate:    SampleRate,
    pub block_size:     usize,
    pub transport_pos:  u64,   // absolute sample position in the timeline
    pub bpm:            f32,
    pub time_sig_num:   u8,
    pub time_sig_denom: u8,
    pub is_playing:     bool,
}

impl ProcessContext {
    #[inline]
    pub fn new(sample_rate: SampleRate, block_size: usize) -> Self {
        Self {
            sample_rate,
            block_size,
            transport_pos: 0,
            bpm: 120.0,
            time_sig_num: 4,
            time_sig_denom: 4,
            is_playing: false,
        }
    }

    /// Samples per beat at current BPM.
    #[inline]
    pub fn samples_per_beat(&self) -> f32 {
        self.sample_rate * 60.0 / self.bpm
    }

    /// Duration of one sample in milliseconds.
    #[inline]
    pub fn sample_duration_ms(&self) -> f32 {
        1000.0 / self.sample_rate
    }

    /// Convert milliseconds to a sample count (truncating).
    #[inline]
    pub fn ms_to_samples(&self, ms: f32) -> usize {
        ((ms * 0.001) * self.sample_rate) as usize
    }

    /// Convert a sample count back to milliseconds.
    #[inline]
    pub fn samples_to_ms(&self, n: usize) -> f32 {
        n as f32 * self.sample_duration_ms()
    }
}
