use crate::{signal::SignalStream, types::{Frequency, Sample, SampleRate}};

#[derive(Debug, Clone, Copy)]
pub enum ShapeKind {
    Tanh,
    Cubic,
    Wavefolder,
    Hardclip
}

#[derive(Debug, Clone, Copy)]
pub struct Waveshaper {
    pub shape_kind: ShapeKind,
}

impl Waveshaper {
    pub fn process_sample(&self, x: Sample) -> Sample {
        match self.shape_kind {
            ShapeKind::Tanh => x.tanh(),
            ShapeKind::Cubic => x - (x.powi(3) / 3.0),
            ShapeKind::Hardclip => x.clamp(-1.0, 1.0),
            ShapeKind::Wavefolder => {
                let abs_x = x.abs();
                if abs_x < 1.0 {
                    x
                } else {
                    let sign = x.signum();
                    sign * (2.0 - (2.0 / abs_x))
                }
            }
        }
    }
}