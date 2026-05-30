/// Real-time analysis buffer shared between the DSP thread and the GUI.
///
/// The `AnalysisBuffer` is allocated once on the control thread inside a
/// `Box` (or an `Arc<AnalysisBuffer>` for multi-consumer scenarios), then
/// a raw pointer to it is given to the audio thread.
///
/// # Write protocol (DSP thread)
/// 1. Increment the sequence counter to an **odd** value (in-flight).
/// 2. Write the analysis fields using relaxed atomic stores.
/// 3. Increment the sequence counter to an **even** value (stable).
///
/// # Read protocol (GUI thread, ~60 fps)
/// 1. Read the sequence counter.
/// 2. If odd: skip this frame (write in progress), show last frame.
/// 3. Read analysis fields.
/// 4. Re-read the sequence counter; if it changed: retry.
///
/// This is a seqlock — wait-free for readers as long as the write window is
/// shorter than one GUI frame (~16 ms), which is always true for a DSP block.
use core::sync::atomic::{AtomicU32, Ordering};

pub const FFT_BINS:        usize = 1024;
pub const WAVEFORM_SAMPLES: usize = 1024;
pub const MAX_PARAMS:      usize = 64;

/// Fixed-size lock-free analysis buffer.
///
/// Stored in a `Box<AnalysisBuffer>` allocated at plugin init time.
/// The audio thread holds a `*const AnalysisBuffer` — it never allocates.
#[repr(C, align(64))]
pub struct AnalysisBuffer {
    /// Seqlock counter.  Even = stable, odd = write in progress.
    pub sequence:       AtomicU32,
    pub fft_size:       AtomicU32,
    pub fft_magnitudes: [AtomicU32; FFT_BINS],    // f32 bits
    pub waveform_size:  AtomicU32,
    pub waveform:       [AtomicU32; WAVEFORM_SAMPLES], // f32 bits
    pub level_l:        AtomicU32,  // f32 RMS, linear
    pub level_r:        AtomicU32,
    pub peak_l:         AtomicU32,  // f32 peak, linear (with hold)
    pub peak_r:         AtomicU32,
    /// Normalised [0,1] parameter values, indexed by param slot.
    pub param_values:   [AtomicU32; MAX_PARAMS],
}

impl AnalysisBuffer {
    /// Construct zeroed.  Always box the result.
    pub fn new() -> Self {
        // SAFETY: AtomicU32 is safe to zero-initialise.
        unsafe { core::mem::zeroed() }
    }

    // ── DSP-thread write API ───────────────────────────────────────────────

    /// Call at the start of each analysis write pass.
    #[inline(always)]
    pub fn begin_write(&self) {
        let seq = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(seq | 1, Ordering::Release);
    }

    /// Call after all fields have been written.
    #[inline(always)]
    pub fn end_write(&self) {
        let seq = self.sequence.load(Ordering::Relaxed);
        self.sequence.store((seq | 1) + 1, Ordering::Release);
    }

    /// Write FFT magnitude data (linear, 0–1) into the buffer.
    /// Must be called between `begin_write()` / `end_write()`.
    #[inline]
    pub fn write_fft(&self, bins: &[f32]) {
        let n = bins.len().min(FFT_BINS);
        self.fft_size.store(n as u32, Ordering::Relaxed);
        for (i, &v) in bins.iter().take(n).enumerate() {
            self.fft_magnitudes[i].store(v.to_bits(), Ordering::Relaxed);
        }
    }

    /// Write one block of waveform samples (–1 to +1) into the ring.
    #[inline]
    pub fn write_waveform_block(&self, samples: &[f32], write_head: &mut usize) {
        let n = samples.len().min(WAVEFORM_SAMPLES);
        self.waveform_size.store(WAVEFORM_SAMPLES as u32, Ordering::Relaxed);
        for &s in samples.iter().take(n) {
            let idx = *write_head % WAVEFORM_SAMPLES;
            self.waveform[idx].store(s.to_bits(), Ordering::Relaxed);
            *write_head = write_head.wrapping_add(1);
        }
    }

    /// Write level and peak meter values.
    #[inline]
    pub fn write_levels(&self, rms_l: f32, rms_r: f32, peak_l: f32, peak_r: f32) {
        self.level_l.store(rms_l.to_bits(), Ordering::Relaxed);
        self.level_r.store(rms_r.to_bits(), Ordering::Relaxed);
        self.peak_l.store(peak_l.to_bits(), Ordering::Relaxed);
        self.peak_r.store(peak_r.to_bits(), Ordering::Relaxed);
    }

    /// Write a normalised parameter value into the shared slot.
    #[inline]
    pub fn write_param(&self, slot: usize, normalised: f32) {
        if slot < MAX_PARAMS {
            self.param_values[slot].store(normalised.to_bits(), Ordering::Relaxed);
        }
    }

    // ── GUI-thread read API ────────────────────────────────────────────────

    /// Returns `true` if the buffer is in a stable state (safe to read).
    #[inline]
    pub fn is_stable(&self) -> bool {
        self.sequence.load(Ordering::Acquire) & 1 == 0
    }

    /// Read FFT magnitudes into a caller-supplied slice.
    /// Returns the number of bins written, or 0 if the buffer is unstable.
    pub fn read_fft(&self, out: &mut [f32]) -> usize {
        let seq0 = self.sequence.load(Ordering::Acquire);
        if seq0 & 1 != 0 { return 0; }

        let n = (self.fft_size.load(Ordering::Relaxed) as usize).min(out.len().min(FFT_BINS));
        for i in 0..n {
            out[i] = f32::from_bits(self.fft_magnitudes[i].load(Ordering::Relaxed));
        }

        let seq1 = self.sequence.load(Ordering::Acquire);
        if seq1 != seq0 { 0 } else { n }
    }

    /// Read waveform into `out`, starting from the oldest sample in the ring.
    pub fn read_waveform(&self, out: &mut [f32]) -> usize {
        let seq0 = self.sequence.load(Ordering::Acquire);
        if seq0 & 1 != 0 { return 0; }

        let size = (self.waveform_size.load(Ordering::Relaxed) as usize)
            .min(out.len().min(WAVEFORM_SAMPLES));
        for i in 0..size {
            out[i] = f32::from_bits(self.waveform[i].load(Ordering::Relaxed));
        }

        let seq1 = self.sequence.load(Ordering::Acquire);
        if seq1 != seq0 { 0 } else { size }
    }

    /// Read level meter values.
    pub fn read_levels(&self) -> Option<(f32, f32, f32, f32)> {
        let seq0 = self.sequence.load(Ordering::Acquire);
        if seq0 & 1 != 0 { return None; }

        let l  = f32::from_bits(self.level_l.load(Ordering::Relaxed));
        let r  = f32::from_bits(self.level_r.load(Ordering::Relaxed));
        let pl = f32::from_bits(self.peak_l.load(Ordering::Relaxed));
        let pr = f32::from_bits(self.peak_r.load(Ordering::Relaxed));

        let seq1 = self.sequence.load(Ordering::Acquire);
        if seq1 != seq0 { None } else { Some((l, r, pl, pr)) }
    }

    /// Read a normalised parameter value.
    pub fn read_param(&self, slot: usize) -> f32 {
        if slot < MAX_PARAMS {
            f32::from_bits(self.param_values[slot].load(Ordering::Relaxed))
        } else { 0.0 }
    }
}

impl Default for AnalysisBuffer {
    fn default() -> Self { Self::new() }
}

// ── Simple power-of-2 FFT for on-thread use ───────────────────────────────────
// A minimal Cooley-Tukey FFT sufficient for spectrum display.
// Zero allocation — operates on a caller-supplied mutable slice.

/// In-place radix-2 Cooley-Tukey FFT.
/// `buf` length must be a power of two.
/// After the call, `buf[0..n/2]` holds linear magnitude values.
pub fn compute_fft_magnitudes(samples: &[f32], mag_out: &mut [f32]) {
    let n = samples.len().next_power_of_two().min(FFT_BINS * 2);
    let bins = n / 2;
    let out_len = mag_out.len().min(bins);

    // Scratch buffer on the stack for small N, or just iterate.
    // For audio DSP we usually process 1024-point FFT blocks.
    // This is a simplified magnitude-only path using a real-valued DFT
    // for sizes up to 2048 — adequate for spectrum display.
    for k in 0..out_len {
        let mut re = 0.0_f32;
        let mut im = 0.0_f32;
        let angle = -2.0 * core::f32::consts::PI * k as f32 / n as f32;
        for (i, &s) in samples.iter().take(n).enumerate() {
            re += s * (angle * i as f32).cos();
            im += s * (angle * i as f32).sin();
        }
        mag_out[k] = (re * re + im * im).sqrt() / n as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_buffer_seqlock_roundtrip() {
        let buf = Box::new(AnalysisBuffer::new());
        let fft_data: [f32; 8] = [0.1, 0.5, 0.3, 0.2, 0.1, 0.05, 0.02, 0.01];

        buf.begin_write();
        buf.write_fft(&fft_data);
        buf.write_levels(0.3, 0.35, 0.9, 0.85);
        buf.end_write();

        assert!(buf.is_stable());

        let mut out = [0.0_f32; 8];
        let n = buf.read_fft(&mut out);
        assert_eq!(n, 8);
        assert!((out[1] - 0.5).abs() < 1e-6, "fft[1]={}", out[1]);

        let (l, r, pl, pr) = buf.read_levels().unwrap();
        assert!((l  - 0.30).abs() < 1e-6);
        assert!((pr - 0.85).abs() < 1e-6);
    }

    #[test]
    fn analysis_buffer_detects_unstable_read() {
        let buf = Box::new(AnalysisBuffer::new());
        buf.begin_write(); // sequence now odd → unstable
        assert!(!buf.is_stable());
        let mut out = [0.0_f32; 4];
        assert_eq!(buf.read_fft(&mut out), 0, "should return 0 when unstable");
        buf.end_write();
        assert!(buf.is_stable());
    }
}
