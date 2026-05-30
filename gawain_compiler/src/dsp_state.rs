// Extracted DSP state logic from interpreter.rs
// This module provides RingDelay and related DSP state utilities for the interpreter.

const MAX_DELAY_SAMPLES: usize = 192_000; // 2 s at 96 kHz

pub struct RingDelay {
    buffer:    Vec<f32>,
    write_pos: usize,
}

impl RingDelay {
    pub fn new() -> Self {
        Self { buffer: vec![0.0_f32; MAX_DELAY_SAMPLES], write_pos: 0 }
    }

    pub fn process(&mut self, stream: &mut [f32], delay_ms: f32, feedback: f32, sr: f32) {
        let d = ((delay_ms * 0.001 * sr) as usize).min(MAX_DELAY_SAMPLES - 1);
        let max = self.buffer.len();
        for s in stream.iter_mut() {
            let rp = if self.write_pos >= d { self.write_pos - d }
                     else                   { max + self.write_pos - d };
            let delayed = self.buffer[rp];
            let wet     = *s + delayed * feedback;
            self.buffer[self.write_pos] = wet;
            self.write_pos = (self.write_pos + 1) % max;
            *s = wet;
        }
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_pos = 0;
    }
}
