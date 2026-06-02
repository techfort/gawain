#![cfg_attr(not(feature = "std"), no_std)]
#![doc = include_str!("../README.md")]

//! # Gawain Core
//!
//! Real-time-safe DSP primitives, signal types, and the SPSC parameter bus for
//! the Gawain audio framework.
//!
//! ## Real-time safety contract
//! Any code path reachable from [`traits::AudioProcessor::process`] or
//! [`traits::StereoProcessor::process_stereo`] must **never**:
//! - allocate or free heap memory
//! - acquire a mutex or rwlock (use [`spsc`] atomics instead)
//! - perform blocking I/O or system calls
//!
//! Violations are caught by `cargo check` in `#[no_std]` builds and by the
//! `gawain_lint` static analysis pass (forthcoming).

pub mod context;
pub mod param;
pub mod primitives;
pub mod signal;
pub mod spsc;
pub mod traits;
pub mod types;

// Flat re-exports for convenience.
pub use context::ProcessContext;
pub use param::{CurveKind, Param, ParamMeta, ParamUnit};
pub use primitives::{BiquadFilter, DelayLine, FilterType, Oscillator, ShapeKind, StereoDelayLine, Waveshaper};
pub use signal::{SignalStream, StereoStream};
pub use traits::{AudioProcessor, GawainNode, GawainPlugin, ParamUpdate, StereoProcessor};
pub use types::{
    AudioUnit, Decibels, Duration, Frequency, Percentage, Sample, SampleRate, WaveType,
};
