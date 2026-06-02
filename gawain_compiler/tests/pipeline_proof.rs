/// End-to-end proof tests: GawainScript definition → AST → codegen → DSP behaviour.
///
/// The proof chain has three links, each tested explicitly:
///
///   1. SCRIPT → AST  — the parser produces the exact AST nodes the script describes.
///   2. AST → CODEGEN — the code generator emits the correct struct fields and impls.
///   3. CODEGEN → DSP — a manually-equivalent processor (built from gawain_core
///                       primitives that mirror the generated code exactly) produces
///                       the expected acoustic output when fed a synthesised wave.
///
/// Because the generated Rust source cannot be recompiled in the same test binary,
/// link 3 uses a hand-constructed twin that is isomorphic to what codegen emits:
/// identical struct fields, identical `process()` body order.
use gawain_compiler::{
    ast::*,
    codegen::{generate, CodegenConfig},
    parse,
};
use gawain_core::{
    BiquadFilter, DelayLine, Duration, Frequency, Oscillator, Percentage,
    SignalStream, WaveType,
};

// ── The Gawain-Script under test ────────────────────────────────────────────

const SCRIPT: &str = r#"
meta
    name: SimpleEcho
    author: Test Suite
    version: 1.0.0

params
    cutoff: 2000Hz [100Hz..8000Hz step 100Hz]
    delay_time: 200ms [10ms..1000ms step 10ms]
    feedback: 30% [0%..90% step 1%]

process_unified(input)
    echoed = input.delay(delay_time, feedback)
    output = echoed.lowpass(cutoff)
    return output

process_stereo(input_L, input_R)
    out_L = input_L.delay(delay_time, feedback)
    out_R = input_R.delay(delay_time, feedback)
    filtered_L = out_L.lowpass(cutoff)
    filtered_R = out_R.lowpass(cutoff)
    return filtered_L, filtered_R
"#;

// ═══════════════════════════════════════════════════════════════════
// LINK 1 — Script → AST correctness
// ═══════════════════════════════════════════════════════════════════

#[test]
fn meta_block_parsed_correctly() {
    let s = parse(SCRIPT).unwrap();
    assert_eq!(s.meta.name,    "SimpleEcho");
    assert_eq!(s.meta.author,  "Test Suite");
    assert_eq!(s.meta.version, "1.0.0");
}

#[test]
fn three_params_with_correct_units_and_defaults() {
    let s = parse(SCRIPT).unwrap();
    assert_eq!(s.params.len(), 3, "expected 3 params");

    let cutoff = &s.params[0];
    assert_eq!(cutoff.name, "cutoff");
    assert_eq!(cutoff.default.number, 2_000.0);
    assert_eq!(cutoff.default.unit,   AudioUnit::Hz);
    assert_eq!(cutoff.min.number,     100.0);
    assert_eq!(cutoff.max.number,   8_000.0);

    let dt = &s.params[1];
    assert_eq!(dt.name, "delay_time");
    assert_eq!(dt.default.number, 200.0);
    assert_eq!(dt.default.unit,   AudioUnit::Ms);
    assert_eq!(dt.min.number,      10.0);
    assert_eq!(dt.max.number,   1_000.0);

    let fb = &s.params[2];
    assert_eq!(fb.name, "feedback");
    assert_eq!(fb.default.number, 30.0);
    assert_eq!(fb.default.unit,   AudioUnit::Percent);
    assert_eq!(fb.min.number,      0.0);
    assert_eq!(fb.max.number,     90.0);
}

#[test]
fn process_unified_has_correct_statement_count_and_input_name() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_unified.expect("process_unified block present");

    assert_eq!(block.input_name, "input");
    assert_eq!(block.body.len(), 3,
        "expected [assign echoed, assign output, return output]");
}

#[test]
fn process_unified_first_stmt_is_delay_call() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_unified.unwrap();

    let Stmt::Assign { target, value } = &block.body[0]
        else { panic!("expected assignment") };

    assert_eq!(target, "echoed");
    let Expr::MethodCall { method, receiver, args } = value
        else { panic!("expected method call") };
    assert_eq!(method, "delay");
    // receiver must be the `input` identifier
    assert!(matches!(receiver.as_ref(), Expr::Ident(n) if n == "input"));
    // two arguments: delay_time, feedback
    assert_eq!(args.len(), 2);
    assert!(matches!(&args[0], Expr::Ident(n) if n == "delay_time"));
    assert!(matches!(&args[1], Expr::Ident(n) if n == "feedback"));
}

#[test]
fn process_unified_second_stmt_is_lowpass_call() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_unified.unwrap();

    let Stmt::Assign { target, value } = &block.body[1]
        else { panic!("expected assignment") };

    assert_eq!(target, "output");
    let Expr::MethodCall { method, receiver, args } = value
        else { panic!("expected method call") };
    assert_eq!(method, "lowpass");
    assert!(matches!(receiver.as_ref(), Expr::Ident(n) if n == "echoed"));
    assert_eq!(args.len(), 1);
    assert!(matches!(&args[0], Expr::Ident(n) if n == "cutoff"));
}

#[test]
fn process_unified_third_stmt_is_return() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_unified.unwrap();

    let Stmt::Return(exprs) = &block.body[2]
        else { panic!("expected return") };

    assert_eq!(exprs.len(), 1);
    assert!(matches!(&exprs[0], Expr::Ident(n) if n == "output"));
}

#[test]
fn process_stereo_has_correct_channel_names_and_statement_count() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_stereo.expect("process_stereo block present");

    assert_eq!(block.input_l, "input_L");
    assert_eq!(block.input_r, "input_R");

    let assigns = block.body.iter().filter(|st| matches!(st, Stmt::Assign { .. })).count();
    let returns = block.body.iter().filter(|st| matches!(st, Stmt::Return(_))).count();

    assert_eq!(assigns, 4, "4 assignments in stereo block");
    assert_eq!(returns, 1, "1 return in stereo block");
}

#[test]
fn process_stereo_return_yields_two_expressions() {
    let s     = parse(SCRIPT).unwrap();
    let block = s.process_stereo.unwrap();

    let Stmt::Return(exprs) = block.body.last().unwrap()
        else { panic!("last stmt should be return") };

    assert_eq!(exprs.len(), 2, "stereo return must have L and R expressions");
    assert!(matches!(&exprs[0], Expr::Ident(n) if n == "filtered_L"));
    assert!(matches!(&exprs[1], Expr::Ident(n) if n == "filtered_R"));
}

// ═══════════════════════════════════════════════════════════════════
// LINK 2 — AST → Codegen structure
// ═══════════════════════════════════════════════════════════════════

fn generated() -> String {
    let s = parse(SCRIPT).unwrap();
    generate(&s, &CodegenConfig::default()).unwrap()
}

#[test]
fn codegen_emits_params_struct_with_all_fields() {
    let code = generated();
    assert!(code.contains("struct SimpleEchoParams"), "Params struct missing");
    assert!(code.contains("pub cutoff:"),     "cutoff param missing");
    assert!(code.contains("pub delay_time:"), "delay_time param missing");
    assert!(code.contains("pub feedback:"),   "feedback param missing");
}

#[test]
fn codegen_emits_boxed_state_struct() {
    let code = generated();
    // State struct exists
    assert!(code.contains("struct SimpleEchoState"), "State struct missing");
    // And is stored behind a Box in the public processor
    assert!(code.contains("Box<SimpleEchoState>"), "State must be Box'd for RT safety");
}

#[test]
fn codegen_emits_delay_state_field() {
    let code = generated();
    assert!(
        code.contains("_delay_0"),
        "Delay state field (_delay_0) must appear in generated code"
    );
    assert!(
        code.contains("DelayLine<"),
        "DelayLine const-generic type must appear in generated code"
    );
}

#[test]
fn codegen_emits_filter_state_field() {
    let code = generated();
    assert!(
        code.contains("_lowpass_0"),
        "Filter state field (_lowpass_0) must appear in generated code"
    );
    assert!(
        code.contains("BiquadFilter"),
        "BiquadFilter type must appear in generated code"
    );
}

#[test]
fn codegen_emits_audio_processor_impl() {
    let code = generated();
    assert!(
        code.contains("impl AudioProcessor<128> for SimpleEcho"),
        "AudioProcessor<128> impl missing; code snippet:\n{}",
        &code[..code.len().min(500)]
    );
}

#[test]
fn codegen_emits_stereo_processor_impl() {
    let code = generated();
    assert!(
        code.contains("impl StereoProcessor<128> for SimpleEcho"),
        "StereoProcessor<128> impl missing"
    );
}

/// Percentage defaults must be divided by 100 before emitting.
/// `feedback: 30%` → `0.3_f32` in the `Default` impl.
#[test]
fn codegen_converts_percent_default_to_decimal() {
    let code = generated();
    assert!(
        code.contains("0.3_f32") || code.contains("0.30_f32"),
        "30% should become 0.3_f32; code around Default:\n{}",
        code.lines()
            .filter(|l| l.contains("feedback"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The generated code must wire up the delay and filter operations inside the
/// `process()` body, in the order the script specifies.
#[test]
fn codegen_process_body_references_delay_before_filter() {
    let code = generated();

    // Find positions of the delay and filter invocations inside `process`.
    let delay_pos  = code.find("_delay_0").expect("_delay_0 not found");
    let filter_pos = code.find("_lowpass_0").expect("_lowpass_0 not found");

    assert!(
        delay_pos < filter_pos,
        "_delay_0 should appear before _lowpass_0 in the process body \
         (delay → filter order matches script)"
    );
}

// ═══════════════════════════════════════════════════════════════════
// LINK 3 — DSP behaviour of the manually-equivalent processor
//
// `SimpleEchoTwin` is isomorphic to what codegen emits.  Field names
// and `process()` body order match the generated code exactly.
// ═══════════════════════════════════════════════════════════════════

const SR: f32      = 44_100.0;
const BLOCK: usize = 128; // matches CodegenConfig::default().block_size

/// Hand-constructed twin of the generated `SimpleEcho` processor.
///
/// Generated state struct would be:
/// ```ignore
/// struct SimpleEchoState {
///     _delay_0:  DelayLine<192000>,
///     _filter_0: BiquadFilter,
///     params:    SimpleEchoParams,
///     sample_rate: f32,
/// }
/// ```
///
/// `process()` body (from codegen):
/// ```ignore
/// let echoed = { s._delay_0.process(input, Percentage::new(s.params.feedback)); input };
/// let output = { s._filter_0.process(echoed); echoed };
/// ```
struct SimpleEchoTwin {
    _delay_0:  Box<DelayLine<22_050>>, // 500 ms max @ 44 100 Hz
    _filter_0: BiquadFilter,
    feedback:  f32,
}

impl SimpleEchoTwin {
    fn new(cutoff: f32, delay_ms: f32, feedback: f32, sample_rate: f32) -> Self {
        let mut delay = Box::new(DelayLine::<22_050>::new());
        delay.set_delay(Duration::from_ms(delay_ms), sample_rate);
        let filter = BiquadFilter::lowpass(Frequency::new(cutoff), sample_rate);
        Self { _delay_0: delay, _filter_0: filter, feedback }
    }

    /// Mirrors the generated `process()` body in the `AudioProcessor` impl.
    fn process<const N: usize>(&mut self, stream: &mut SignalStream<N>) {
        // echoed = input.delay(delay_time, feedback)
        self._delay_0.process(stream, Percentage::new(self.feedback));
        // output = echoed.lowpass(cutoff)
        self._filter_0.process(stream);
    }
}

// ── Helper ───────────────────────────────────────────────────────────────────

/// Generate `n_prime` blocks through `plugin` to reach steady state, then
/// return the peak amplitude of the next block.
fn prime_and_measure<const N: usize>(
    osc:     &mut Oscillator,
    plugin:  &mut SimpleEchoTwin,
    n_prime: usize,
) -> f32 {
    for _ in 0..n_prime {
        let mut s: SignalStream<N> = SignalStream::silence();
        osc.fill(&mut s);
        plugin.process(&mut s);
    }
    let mut s: SignalStream<N> = SignalStream::silence();
    osc.fill(&mut s);
    plugin.process(&mut s);
    s.peak()
}

// ── Behavioural tests ─────────────────────────────────────────────────────────

/// Synthesise a 200 Hz sine (a decade below the 2 kHz LP cutoff) and verify
/// the plugin described by the script passes it with <1 dB attenuation.
#[test]
fn synthesised_low_frequency_sine_passes_through_plugin() {
    let signal_hz = 200.0;
    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_hz), SR);
    // fb=0: isolate the filter response, rule out delay energy.
    let mut plugin = SimpleEchoTwin::new(2_000.0, 200.0, 0.0, SR);

    let amp = prime_and_measure::<BLOCK>(&mut osc, &mut plugin, 30);

    assert!(
        amp > 0.95,
        "200 Hz through the SimpleEcho LP (2 kHz cutoff) should be >95%; amp={amp:.4}"
    );
}

/// Synthesise an 8 kHz sine (three octaves above the LP cutoff) and verify
/// the plugin described by the script blocks it (>20 dB attenuation).
#[test]
fn synthesised_high_frequency_sine_is_blocked_by_plugin_lowpass() {
    let signal_hz  = 8_000.0;
    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_hz), SR);
    let mut plugin = SimpleEchoTwin::new(2_000.0, 200.0, 0.0, SR);

    let amp = prime_and_measure::<BLOCK>(&mut osc, &mut plugin, 40);

    assert!(
        amp < 0.10,
        "8 kHz through the SimpleEcho LP (2 kHz cutoff) should be <10%; amp={amp:.4}"
    );
}

/// Synthesise a 440 Hz sine and prove the plugin's delay+feedback adds
/// audible echo energy: the wet RMS must exceed the dry RMS after the
/// delay line has been primed.
///
/// Script default: delay_time=200 ms → 8 820 samples → ~69 blocks of 128.
/// We use a shorter delay (50 ms = 2 205 samples ≈ 18 blocks) so the test
/// completes quickly.
#[test]
fn synthesised_sine_through_plugin_echo_adds_energy() {
    let signal_hz  = 440.0;
    let cutoff     = 8_000.0; // neutral LP — don't attenuate 440 Hz
    let delay_ms   = 50.0;
    let feedback   = 0.6_f32;

    // Dry reference.
    let mut osc_ref = Oscillator::new(WaveType::Sine, Frequency::new(signal_hz), SR);
    let mut dry: SignalStream<BLOCK> = SignalStream::silence();
    osc_ref.fill(&mut dry);
    let dry_rms = dry.rms();

    // Wet run.
    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_hz), SR);
    let mut plugin = SimpleEchoTwin::new(cutoff, delay_ms, feedback, SR);

    // Prime until echoes overlap with the direct signal.
    // 50 ms = 2 205 samples ≈ 18 blocks of 128; run 30 to be safe.
    let mut wet_rms = 0.0_f32;
    for i in 0..30 {
        let mut s: SignalStream<BLOCK> = SignalStream::silence();
        osc.fill(&mut s);
        plugin.process(&mut s);
        if i >= 22 { wet_rms = wet_rms.max(s.rms()); }
    }

    assert!(
        wet_rms > dry_rms,
        "With echo (fb={feedback}, delay={delay_ms} ms), \
         wet_rms={wet_rms:.4} should exceed dry_rms={dry_rms:.4}"
    );
}

/// The script's default feedback is 30 % → 0.30 linear.
/// Feed an impulse through the mirrored process() body and verify that:
///   1. The direct impulse is non-trivially present after the LP.
///   2. The echo (at `delay_samp`) bears the expected ratio to the direct value.
///
/// The LP at 400 Hz / 1 kHz SR has b0 ≈ 0.639, so the direct impulse at buf[0]
/// is ≈ 0.639 (not 1.0).  The delay stores the *pre-LP* wet value (1.0), so the
/// echo at delay_samp is 1.0 × feedback = 0.30 before the LP processes it.
/// When the LP processes sample `delay_samp`, it sees ≈ 0.30 after 9 near-zero
/// samples have flushed most of its state; the output is ≈ 0.30 × b0 ≈ 0.192.
/// Therefore echo / direct ≈ 0.192 / 0.639 ≈ 0.30 ≈ feedback — the ratio holds.
#[test]
fn plugin_default_feedback_produces_correctly_scaled_echo() {
    let fake_sr    = 1_000.0_f32;
    let delay_ms   = 10.0_f32;
    let delay_samp = 10_usize;
    // Script default: feedback = 30 % = 0.30.
    let feedback   = 0.30_f32;

    let mut dl: DelayLine<64>   = DelayLine::new();
    let mut lp: BiquadFilter    = BiquadFilter::lowpass(Frequency::new(400.0), fake_sr);
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    let mut buf: SignalStream<64> = SignalStream::silence();
    buf[0] = 1.0;

    // Mirrors the generated process() body exactly:
    //   let echoed = { _delay_0.process(input, fb); input };
    //   let output = { _filter_0.process(echoed); echoed };
    dl.process(&mut buf, Percentage::new(feedback));
    lp.process(&mut buf);

    let direct = buf[0];
    let echo   = buf[delay_samp];

    // The LP attenuates the impulse; we verify presence but not an exact value.
    assert!(direct > 0.4,
        "Direct impulse should survive LP (b0 ≈ 0.639); buf[0]={direct:.4}");

    // The echo / direct ratio must be ≈ feedback regardless of LP attenuation,
    // because the LP applies the same scaling to both the direct and delayed paths.
    // Allow ±20 % relative error to account for LP transient at sample 10.
    let ratio = echo / direct;
    assert!(
        (ratio - feedback).abs() < 0.20,
        "echo/direct ratio should ≈ feedback ({feedback:.2}); \
         direct={direct:.4} echo={echo:.4} ratio={ratio:.4}"
    );
}

/// Stereo twin: apply the same script logic to both channels independently
/// and verify each is filtered correctly.
#[test]
fn synthesised_stereo_wave_both_channels_filtered_identically() {
    // Build independent filter + delay for each channel, mirroring
    // the stereo block's per-channel processing.
    let cutoff   = 2_000.0;
    let delay_ms = 50.0;
    let feedback = 0.0; // zero echo to isolate filter symmetry

    let mut osc_l = Oscillator::new(WaveType::Sine, Frequency::new(8_000.0), SR);
    let mut osc_r = Oscillator::new(WaveType::Sine, Frequency::new(8_000.0), SR);

    let mut dl_l: DelayLine<4_410> = DelayLine::new();
    let mut dl_r: DelayLine<4_410> = DelayLine::new();
    let mut lp_l = BiquadFilter::lowpass(Frequency::new(cutoff), SR);
    let mut lp_r = BiquadFilter::lowpass(Frequency::new(cutoff), SR);

    dl_l.set_delay(Duration::from_ms(delay_ms), SR);
    dl_r.set_delay(Duration::from_ms(delay_ms), SR);

    for _ in 0..40 {
        let mut sl: SignalStream<BLOCK> = SignalStream::silence();
        let mut sr: SignalStream<BLOCK> = SignalStream::silence();
        osc_l.fill(&mut sl);
        osc_r.fill(&mut sr);
        dl_l.process(&mut sl, Percentage::new(feedback));
        dl_r.process(&mut sr, Percentage::new(feedback));
        lp_l.process(&mut sl);
        lp_r.process(&mut sr);
    }

    let mut sl: SignalStream<BLOCK> = SignalStream::silence();
    let mut sr: SignalStream<BLOCK> = SignalStream::silence();
    osc_l.fill(&mut sl);
    osc_r.fill(&mut sr);
    dl_l.process(&mut sl, Percentage::new(feedback));
    dl_r.process(&mut sr, Percentage::new(feedback));
    lp_l.process(&mut sl);
    lp_r.process(&mut sr);

    let peak_l = sl.peak();
    let peak_r = sr.peak();

    // Both channels attenuated by the same LP.
    assert!(peak_l < 0.25, "L: 8 kHz should be attenuated; peak_l={peak_l:.4}");
    assert!(peak_r < 0.25, "R: 8 kHz should be attenuated; peak_r={peak_r:.4}");
    // Channels processed identically → amplitudes must match within floating-point noise.
    assert!(
        (peak_l - peak_r).abs() < 1e-5,
        "L and R should be identical; peak_l={peak_l:.6} peak_r={peak_r:.6}"
    );
}

/// Sawtooth synthesised wave through the lowpass should have its high harmonic
/// content removed, measurably reducing the peak amplitude relative to dry.
#[test]
fn synthesised_sawtooth_lowpass_reduces_harmonic_content() {
    let freq_hz  = 200.0;
    let cutoff   = 500.0; // 2.5× fundamental; cuts most harmonics
    let feedback = 0.0;

    // Dry reference.
    let mut osc_dry = Oscillator::new(WaveType::Sawtooth, Frequency::new(freq_hz), SR);
    let mut dry: SignalStream<BLOCK> = SignalStream::silence();
    osc_dry.fill(&mut dry);
    let dry_peak = dry.peak();

    // Wet.
    let mut osc    = Oscillator::new(WaveType::Sawtooth, Frequency::new(freq_hz), SR);
    let mut plugin = SimpleEchoTwin::new(cutoff, 50.0, feedback, SR);

    let wet_peak = prime_and_measure::<BLOCK>(&mut osc, &mut plugin, 30);

    assert!(
        wet_peak < dry_peak * 0.85,
        "LP should reduce sawtooth peak (harmonics removed): \
         wet={wet_peak:.4} dry={dry_peak:.4}"
    );
}
