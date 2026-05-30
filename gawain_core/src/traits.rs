use crate::{context::ProcessContext, signal::SignalStream};

/// Core real-time-safe trait for mono/unified DSP processors.
///
/// Implementations MUST NOT:
///   - allocate heap memory (`Vec`, `Box`, `String`, etc.)
///   - hold or acquire mutex/rwlock guards
///   - perform blocking I/O or system calls
///
/// All stateful data (delay lines, filter state, oscillator phase) must be
/// stored in `self` and pre-allocated during construction.
pub trait AudioProcessor<const N: usize>: Send {
    /// Process one block of `N` samples in place.
    fn process(&mut self, ctx: &ProcessContext, stream: &mut SignalStream<N>);

    /// Called on the control thread when the host changes sample rate or
    /// block size. May allocate. Default: no-op.
    fn prepare(&mut self, _ctx: &ProcessContext) {}

    /// Called on the control thread to reset all state (silence buffers,
    /// reset filter history, etc.). Must not allocate.
    fn reset(&mut self) {}
}

/// Explicit stereo processor with separate left/right paths.
pub trait StereoProcessor<const N: usize>: Send {
    fn process_stereo(
        &mut self,
        ctx: &ProcessContext,
        left:  &mut SignalStream<N>,
        right: &mut SignalStream<N>,
    );

    fn prepare(&mut self, _ctx: &ProcessContext) {}
    fn reset(&mut self) {}
}

/// Blanket: any `StereoProcessor` can also act as a unified processor
/// by treating both channels identically.
pub struct UnifiedAdapter<P, const N: usize>(pub P);

impl<P: StereoProcessor<N>, const N: usize> AudioProcessor<N> for UnifiedAdapter<P, N> {
    fn process(&mut self, ctx: &ProcessContext, stream: &mut SignalStream<N>) {
        // Clone into a scratch right channel (stack-allocated).
        let mut right = stream.clone();
        self.0.process_stereo(ctx, stream, &mut right);
        // Mix both channels back to mono.
        stream.lerp_mix(&right, 0.5);
    }

    fn prepare(&mut self, ctx: &ProcessContext) {
        self.0.prepare(ctx);
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

/// A named DSP node that carries metadata alongside its processing.
pub trait GawainNode<const N: usize>: AudioProcessor<N> {
    fn node_name(&self) -> &'static str;
    fn node_version(&self) -> (u16, u16, u16); // (major, minor, patch)
}

/// Parameter update event, sent from control thread to audio thread
/// via the SPSC queue — must be `Copy` (no heap).
#[derive(Debug, Clone, Copy)]
pub struct ParamUpdate {
    pub param_id: u32,
    pub value:    f32,
}
