#![allow(unexpected_cfgs)]
/// Integration tests for the #[gawain_plugin] proc macro.

use gawain_core::{
    AudioProcessor, BiquadFilter, FilterType, Frequency, GawainPlugin, Param, ProcessContext,
    SignalStream,
};
use gawain_macro::gawain_plugin;

// ── Minimal plugin ────────────────────────────────────────────────────────────

#[gawain_plugin(block_size = 128, name = "TestFilter", version = "1.2.3")]
pub struct TestFilter {
    #[param(min = 20.0, max = 20000.0, default = 1000.0, unit = "Hz", curve = "log", label = "Cutoff")]
    pub cutoff: Param,

    #[param(min = 0.0, max = 100.0, default = 50.0, unit = "%", label = "Level")]
    pub level: Param,

    #[state]
    filter: BiquadFilter,
    sample_rate: f32,
}

impl TestFilter {
    fn audio_process(&mut self, _ctx: &ProcessContext, stream: &mut SignalStream<128>) {
        self.filter.update(
            FilterType::Lowpass,
            Frequency::new(self.cutoff.get()),
            0.7071,
            self.sample_rate,
        );
        self.filter.process(stream);
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[test]
fn plugin_name_and_version() {
    assert_eq!(TestFilter::name(), "TestFilter");
    assert_eq!(TestFilter::version(), (1, 2, 3));
}

#[test]
fn param_defs_correct_count_and_ids() {
    let defs = TestFilter::param_defs();
    assert_eq!(defs.len(), 2);
    assert_eq!(defs[0].id, "cutoff");
    assert_eq!(defs[1].id, "level");
}

#[test]
fn param_defs_correct_metadata() {
    let defs = TestFilter::param_defs();
    let cutoff = &defs[0];
    assert_eq!(cutoff.label, "Cutoff");
    assert!((cutoff.min  - 20.0).abs()    < f32::EPSILON);
    assert!((cutoff.max  - 20000.0).abs() < f32::EPSILON);
    assert!((cutoff.default - 1000.0).abs() < f32::EPSILON);
}

#[test]
fn create_initialises_defaults() {
    let p = TestFilter::create(44100.0);
    assert!((p.cutoff.get() - 1000.0).abs() < f32::EPSILON, "cutoff default");
    assert!((p.level.get()  - 50.0).abs()   < f32::EPSILON, "level default");
}

#[test]
fn get_and_set_param_by_id() {
    let mut p = TestFilter::create(44100.0);
    assert!(p.set_param("cutoff", 8000.0));
    assert!((p.get_param("cutoff").unwrap() - 8000.0).abs() < f32::EPSILON);
    assert!(!p.set_param("nonexistent", 0.0));
    assert!(p.get_param("nonexistent").is_none());
}

#[test]
fn set_param_clamps_to_range() {
    let mut p = TestFilter::create(44100.0);
    p.set_param("cutoff", 99999.0);
    // Param::set() clamps to meta.max (20000.0)
    assert!((p.cutoff.get() - 20000.0).abs() < f32::EPSILON);
}

#[test]
fn audio_processor_impl_runs() {
    let mut p = TestFilter::create(44100.0);
    let ctx   = ProcessContext::new(44100.0, 128);
    let mut stream = SignalStream::<128>::silence();
    // Fill with a signal
    for s in stream.as_mut_slice() { *s = 1.0; }
    <TestFilter as AudioProcessor<128>>::process(&mut p, &ctx, &mut stream);
    // Filter processed — should still be non-NaN (not testing specific values)
    assert!(stream.as_slice().iter().all(|s| s.is_finite()));
}

#[test]
fn reset_clears_state() {
    let mut p = TestFilter::create(44100.0);
    // Run some signal through to prime the filter state
    let ctx = ProcessContext::new(44100.0, 128);
    let mut stream = SignalStream::<128>::silence();
    for s in stream.as_mut_slice() { *s = 1.0; }
    <TestFilter as AudioProcessor<128>>::process(&mut p, &ctx, &mut stream);
    // Reset should clear without panicking
    <TestFilter as AudioProcessor<128>>::reset(&mut p);
}
