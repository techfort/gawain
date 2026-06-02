/// Integration tests for gawain_core DSP primitives.
///
/// Each section proves one layer of the signal chain before the full
/// end-to-end pipeline proof in gawain_compiler/tests/pipeline_proof.rs.
use gawain_core::{
    BiquadFilter, DelayLine, Duration, FilterType, Frequency, Oscillator, Percentage,
    SignalStream, WaveType, Waveshaper, ShapeKind
};

const SR: f32      = 44_100.0;
const BLOCK: usize = 512;

// ═══════════════════════════════════════════════════════════════════
// § 1  OSCILLATOR — shape, amplitude, and frequency accuracy
// ═══════════════════════════════════════════════════════════════════

/// Unity-gain sine: no sample should exceed 1.0 or go below -1.0.
#[test]
fn sine_amplitude_is_unity() {
    let mut osc = Oscillator::new(WaveType::Sine, Frequency::new(440.0), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    let peak = buf.peak();
    assert!(
        peak > 0.99 && peak <= 1.001,
        "Sine peak should be ≈1.0, got {peak}"
    );
}

/// A 440 Hz tone at SR=44 100 should produce ≈440×2 = 880 zero-crossings
/// per second, ≈ `BLOCK/SR × 880` crossings per block.
#[test]
fn sine_frequency_is_accurate() {
    let freq_hz = 1_000.0_f32;
    let mut osc = Oscillator::new(WaveType::Sine, Frequency::new(freq_hz), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    // Count positive-going zero crossings.
    let crossings = buf
        .as_slice()
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();

    // Expected full cycles in the block (truncated).
    let expected_cycles = (BLOCK as f32 * freq_hz / SR) as usize;
    assert!(
        crossings == expected_cycles || crossings == expected_cycles + 1,
        "Expected ~{expected_cycles} zero-crossings, got {crossings}"
    );
}

/// Square wave: every sample must be exactly +1.0 or -1.0.
#[test]
fn square_wave_is_binary() {
    let mut osc = Oscillator::new(WaveType::Square, Frequency::new(200.0), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    for (i, &s) in buf.as_slice().iter().enumerate() {
        assert!(
            (s - 1.0).abs() < 1e-6 || (s + 1.0).abs() < 1e-6,
            "Sample {i} = {s:.6} is not ±1.0"
        );
    }
}

/// Sawtooth wave spans the full [-1, +1] range.
#[test]
fn sawtooth_spans_full_range() {
    let mut osc = Oscillator::new(WaveType::Sawtooth, Frequency::new(50.0), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    let peak = buf.peak();
    let min  = buf.as_slice().iter().cloned().fold(f32::INFINITY, f32::min);

    assert!(peak > 0.99, "Sawtooth max should be ≈+1, got {peak}");
    assert!(min < -0.99, "Sawtooth min should be ≈-1, got {min}");
}

/// Triangle wave is symmetric and bounded.
#[test]
fn triangle_wave_is_symmetric() {
    let mut osc = Oscillator::new(WaveType::Triangle, Frequency::new(50.0), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    let peak = buf.peak();
    let min  = buf.as_slice().iter().cloned().fold(f32::INFINITY, f32::min);

    // Both extrema should reach within 2% of ±1.
    assert!(peak > 0.98, "Triangle peak should be ≈1, got {peak}");
    assert!(min < -0.98, "Triangle min should be ≈-1, got {min}");
    // Peak and trough amplitudes are symmetric.
    assert!((peak + min).abs() < 0.02, "Triangle should be DC-balanced");
}

/// `fill()` followed by `mix_into(gain=0.5)` leaves a stream at ~1.5× amplitude.
#[test]
fn oscillator_mix_into_accumulates() {
    let mut osc1 = Oscillator::new(WaveType::Sine, Frequency::new(440.0), SR);
    let mut osc2 = Oscillator::new(WaveType::Sine, Frequency::new(440.0), SR);

    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc1.fill(&mut buf);           // fills at gain=1.0
    osc2.mix_into(&mut buf, 0.5); // adds a half-amplitude copy

    let peak = buf.peak();
    // Coherent sum at same phase and frequency → peaks add: 1.0 + 0.5 = 1.5
    assert!(
        peak > 1.4 && peak < 1.6,
        "Coherent mix should produce ≈1.5 peak, got {peak}"
    );
}

// ═══════════════════════════════════════════════════════════════════
// § 2  BIQUAD FILTER — frequency response
// ═══════════════════════════════════════════════════════════════════

/// Helper: run `blocks_to_prime` blocks through the filter (discarded),
/// then measure the peak of the next block.
fn steady_state_peak(
    freq_hz:       f32,
    cutoff_hz:     f32,
    kind:          FilterType,
    blocks_to_prime: usize,
) -> f32 {
    let q = gawain_core::primitives::filter::BUTTERWORTH_Q;
    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(freq_hz), SR);
    let mut filter = BiquadFilter::new(kind, Frequency::new(cutoff_hz), q, SR);

    for _ in 0..blocks_to_prime {
        let mut s: SignalStream<BLOCK> = SignalStream::silence();
        osc.fill(&mut s);
        filter.process(&mut s);
    }

    let mut s: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut s);
    filter.process(&mut s);
    s.peak()
}

/// A tone a decade below the cutoff passes through with <1 dB attenuation.
#[test]
fn lowpass_passes_signal_well_below_cutoff() {
    let amp = steady_state_peak(200.0, 2_000.0, FilterType::Lowpass, 20);
    assert!(amp > 0.95, "200 Hz through 2 kHz LP should pass, peak={amp}");
}

/// A tone three octaves above the cutoff is attenuated by >20 dB.
#[test]
fn lowpass_attenuates_signal_well_above_cutoff() {
    // 8 kHz signal, 1 kHz cutoff → ratio = 8 → 2nd-order: ~1/sqrt(1+8^4) ≈ 0.016
    let amp = steady_state_peak(8_000.0, 1_000.0, FilterType::Lowpass, 30);
    assert!(
        amp < 0.10,
        "8 kHz through 1 kHz LP should be heavily attenuated, peak={amp}"
    );
}

/// At the cutoff frequency a Butterworth LP should be within ±10% of −3 dB (0.707).
#[test]
fn lowpass_is_minus3db_at_cutoff() {
    let cutoff = 1_000.0;
    let amp    = steady_state_peak(cutoff, cutoff, FilterType::Lowpass, 30);
    assert!(
        (amp - 0.707).abs() < 0.10,
        "At cutoff, Butterworth LP should be ≈0.707, got {amp}"
    );
}

/// Highpass is the complement: it passes tones well above the cutoff.
#[test]
fn highpass_passes_signal_well_above_cutoff() {
    let amp = steady_state_peak(8_000.0, 1_000.0, FilterType::Highpass, 20);
    assert!(amp > 0.90, "8 kHz through 1 kHz HP should pass, peak={amp}");
}

/// Highpass blocks DC-like tones below the cutoff.
#[test]
fn highpass_attenuates_signal_well_below_cutoff() {
    let amp = steady_state_peak(100.0, 2_000.0, FilterType::Highpass, 30);
    assert!(
        amp < 0.10,
        "100 Hz through 2 kHz HP should be attenuated, peak={amp}"
    );
}

/// Calling `reset()` clears filter memory: a second run on silence should
/// produce silence (no ringing bleed from the first run).
#[test]
fn filter_reset_clears_state() {
    let q      = gawain_core::primitives::filter::BUTTERWORTH_Q;
    let mut f  = BiquadFilter::new(FilterType::Lowpass, Frequency::new(500.0), q, SR);

    // Drive filter hard with high-frequency content.
    let mut osc = Oscillator::new(WaveType::Square, Frequency::new(400.0), SR);
    let mut s: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut s);
    f.process(&mut s);

    // Reset, then pass silence.
    f.reset();
    let mut quiet: SignalStream<BLOCK> = SignalStream::silence();
    f.process(&mut quiet);

    assert!(
        quiet.peak() < 1e-6,
        "After reset, silence should stay silent; peak={}", quiet.peak()
    );
}

// ═══════════════════════════════════════════════════════════════════
// § 3  DELAY LINE — timing and feedback accuracy
// ═══════════════════════════════════════════════════════════════════

/// A single impulse through a delay of `D` samples emerges at exactly sample D.
/// We use a synthetic sample rate (1 000 Hz) so 10 ms = exactly 10 samples,
/// and a block larger than the delay so the echo lands in the same buffer.
#[test]
fn delay_echoes_at_exact_sample_position() {
    let fake_sr    = 1_000.0_f32;
    let delay_ms   = 10.0_f32;
    let delay_samp = 10_usize;
    let feedback   = 0.5_f32;

    let mut dl: DelayLine<64> = DelayLine::new();
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    // Impulse at position 0, rest silent.
    let mut buf: SignalStream<64> = SignalStream::silence();
    buf[0] = 1.0;

    dl.process(&mut buf, Percentage::new(feedback));

    // Original impulse passes through unchanged (nothing in the delay buffer yet).
    assert!((buf[0] - 1.0).abs() < 1e-6, "buf[0]={}", buf[0]);

    // Gap between impulse and echo must be silent.
    for i in 1..delay_samp {
        assert!(
            buf[i].abs() < 1e-6,
            "buf[{i}]={} should be silent in the gap", buf[i]
        );
    }

    // First echo: input was 1.0, stored as wet=1.0, read back * feedback.
    assert!(
        (buf[delay_samp] - feedback).abs() < 1e-6,
        "First echo at sample {delay_samp} should be {feedback}, got {}", buf[delay_samp]
    );
}

/// Repeated feedback multiplications produce geometrically decaying echoes.
///
/// Impulse of 1.0, delay=10, feedback=0.5 → echoes at 10, 20, 30, …
/// with amplitudes 0.5, 0.25, 0.125.
#[test]
fn delay_feedback_produces_geometric_decay() {
    let fake_sr  = 1_000.0_f32;
    let delay_ms = 10.0_f32;
    let feedback = 0.5_f32;

    let mut dl: DelayLine<256> = DelayLine::new();
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    let mut buf: SignalStream<256> = SignalStream::silence();
    buf[0] = 1.0;

    dl.process(&mut buf, Percentage::new(feedback));

    let echo1 = buf[10];
    let echo2 = buf[20];
    let echo3 = buf[30];

    assert!((echo1 - 0.5_f32).abs() < 1e-5,   "echo1={echo1}");
    assert!((echo2 - 0.25_f32).abs() < 1e-5,  "echo2={echo2}");
    assert!((echo3 - 0.125_f32).abs() < 1e-5, "echo3={echo3}");
}

/// Feedback=0 means no echo at all — the delay becomes a pure buffer shift.
#[test]
fn delay_with_zero_feedback_produces_no_echo() {
    let fake_sr  = 1_000.0_f32;
    let delay_ms = 10.0_f32;

    let mut dl: DelayLine<64> = DelayLine::new();
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    let mut buf: SignalStream<64> = SignalStream::silence();
    buf[0] = 1.0;

    dl.process(&mut buf, Percentage::new(0.0));

    // With fb=0: wet = input + delayed*0 = input. At position 10, input=0 → 0.
    assert!(
        buf[10].abs() < 1e-6,
        "With fb=0, no echo should appear; buf[10]={}", buf[10]
    );
}

/// `reset()` zeroes the delay buffer: no bleed from a previous run.
#[test]
fn delay_reset_clears_buffer() {
    let fake_sr  = 1_000.0_f32;
    let delay_ms = 5.0_f32;
    let feedback = 0.8_f32;

    let mut dl: DelayLine<64> = DelayLine::new();
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    // First pass: fill with content.
    let mut buf: SignalStream<64> = SignalStream::silence();
    buf[0] = 1.0;
    dl.process(&mut buf, Percentage::new(feedback));

    // Reset and pass silence.
    dl.reset();
    let mut quiet: SignalStream<64> = SignalStream::silence();
    dl.process(&mut quiet, Percentage::new(feedback));

    assert!(
        quiet.peak() < 1e-6,
        "After reset, silence should stay silent; peak={}", quiet.peak()
    );
}

// ═══════════════════════════════════════════════════════════════════
// § 4  SIGNAL STREAM — block utilities
// ═══════════════════════════════════════════════════════════════════

#[test]
fn stream_peak_finds_maximum_absolute_value() {
    let mut s: SignalStream<8> = SignalStream::silence();
    s[3] = -0.9;
    s[6] =  0.7;
    assert!((s.peak() - 0.9).abs() < 1e-6);
}

#[test]
fn stream_rms_of_unity_square_wave_is_one() {
    // A ±1 square wave has RMS = 1.
    let mut s: SignalStream<8> = SignalStream::silence();
    for (i, v) in s.as_mut_slice().iter_mut().enumerate() {
        *v = if i % 2 == 0 { 1.0 } else { -1.0 };
    }
    assert!((s.rms() - 1.0).abs() < 1e-6, "RMS of ±1 square={}", s.rms());
}

#[test]
fn stream_hard_clip_limits_to_unity() {
    let mut s: SignalStream<4> = SignalStream::silence();
    s[0] =  2.0;
    s[1] = -3.5;
    s[2] =  0.5;
    s[3] = -0.5;
    s.hard_clip();
    assert!((s[0] - 1.0).abs() < 1e-6);
    assert!((s[1] + 1.0).abs() < 1e-6);
    assert!((s[2] - 0.5).abs() < 1e-6);
    assert!((s[3] + 0.5).abs() < 1e-6);
}

#[test]
fn stream_lerp_mix_interpolates_correctly() {
    let mut a: SignalStream<4> = SignalStream::silence();
    let mut b: SignalStream<4> = SignalStream::silence();
    a.fill(0.0);
    b.fill(1.0);
    a.lerp_mix(&b, 0.5);
    for s in a.as_slice() {
        assert!((s - 0.5).abs() < 1e-6, "lerp at t=0.5 should give 0.5, got {s}");
    }
}

// ═══════════════════════════════════════════════════════════════════
// § 5  SPSC — lock-free parameter bus
// ═══════════════════════════════════════════════════════════════════

use gawain_core::{spsc, ParamUpdate};

#[test]
fn spsc_delivers_param_update_to_audio_thread() {
    let (tx, rx, _storage) = spsc::channel::<ParamUpdate, 8>();

    tx.try_send(ParamUpdate { param_id: 0, value: 2_000.0 }).unwrap();
    tx.try_send(ParamUpdate { param_id: 1, value: 0.5 }).unwrap();

    let p0 = rx.try_recv().expect("should have an item");
    let p1 = rx.try_recv().expect("should have an item");

    assert_eq!(p0.param_id, 0);
    assert!((p0.value - 2_000.0).abs() < 1e-6);
    assert_eq!(p1.param_id, 1);
    assert!((p1.value - 0.5).abs() < 1e-6);
    assert!(rx.try_recv().is_none(), "queue should be empty");
}

#[test]
fn spsc_is_non_blocking_when_full() {
    let (tx, _rx, _storage) = spsc::channel::<u32, 4>();
    for i in 0..4 { tx.try_send(i).unwrap(); }
    // Buffer is full — this must NOT block or panic.
    let result = tx.try_send(99);
    assert!(result.is_err(), "should return Err on full queue");
}

#[test]
fn spsc_drain_processes_all_pending_values() {
    let (tx, rx, _storage) = spsc::channel::<u32, 8>();
    for i in 0..5 { tx.try_send(i).unwrap(); }

    let mut collected = Vec::new();
    rx.drain(|v| collected.push(v));

    assert_eq!(collected, vec![0, 1, 2, 3, 4]);
    assert!(rx.is_empty());
}

// ═══════════════════════════════════════════════════════════════════
// § 6  FULL DSP CHAIN — synthesize → process → verify
//
//  This exactly mirrors what the GawainScript plugin:
//
//      process_unified(input)
//          echoed = input.delay(delay_time, feedback)
//          output = echoed.lowpass(cutoff)
//          return output
//
//  would compile to, exercised with real waves.
// ═══════════════════════════════════════════════════════════════════

/// Hand-built equivalent of the GawainScript SimpleEcho plugin.
/// Fields mirror what the codegen emits into `<Name>State`.
struct SimpleEchoEquivalent {
    _delay_0:  Box<DelayLine<22_050>>, // 500 ms @ 44 100 Hz (352 KB — safe to box)
    _filter_0: BiquadFilter,
    feedback:  f32,
}

impl SimpleEchoEquivalent {
    fn new(cutoff_hz: f32, delay_ms: f32, feedback: f32, sample_rate: f32) -> Self {
        let mut delay = Box::new(DelayLine::<22_050>::new());
        delay.set_delay(Duration::from_ms(delay_ms), sample_rate);
        let filter = BiquadFilter::lowpass(Frequency::new(cutoff_hz), sample_rate);
        Self { _delay_0: delay, _filter_0: filter, feedback }
    }

    /// Mirrors the generated `process()` body:
    ///   let echoed = { _delay_0.process(input, fb); input };
    ///   let output = { _filter_0.process(echoed); echoed };
    fn process<const N: usize>(&mut self, stream: &mut SignalStream<N>) {
        self._delay_0.process(stream, Percentage::new(self.feedback));
        self._filter_0.process(stream);
    }
}

/// A signal well below the lowpass cutoff should reach the output mostly intact.
#[test]
fn chain_low_frequency_sine_passes_through_unattenuated() {
    let cutoff      = 2_000.0;
    let signal_freq = 200.0; // a decade below cutoff
    let delay_ms    = 50.0;
    let feedback    = 0.0; // zero echo to isolate the filter

    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_freq), SR);
    let mut plugin = SimpleEchoEquivalent::new(cutoff, delay_ms, feedback, SR);

    // Prime 20 blocks so the filter is in steady state.
    for _ in 0..20 {
        let mut s: SignalStream<BLOCK> = SignalStream::silence();
        osc.fill(&mut s);
        plugin.process(&mut s);
    }
    let mut s: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut s);
    plugin.process(&mut s);

    assert!(
        s.peak() > 0.95,
        "200 Hz through 2 kHz LP should be >95% amplitude, got {}", s.peak()
    );
}

/// A signal well above the lowpass cutoff must be heavily suppressed.
#[test]
fn chain_high_frequency_sine_is_blocked_by_lowpass() {
    let cutoff      = 1_000.0;
    let signal_freq = 8_000.0; // three octaves above cutoff
    let delay_ms    = 50.0;
    let feedback    = 0.0;

    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_freq), SR);
    let mut plugin = SimpleEchoEquivalent::new(cutoff, delay_ms, feedback, SR);

    for _ in 0..30 {
        let mut s: SignalStream<BLOCK> = SignalStream::silence();
        osc.fill(&mut s);
        plugin.process(&mut s);
    }
    let mut s: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut s);
    plugin.process(&mut s);

    assert!(
        s.peak() < 0.10,
        "8 kHz through 1 kHz LP should be <10% amplitude, got {}", s.peak()
    );
}

/// Once echoes have accumulated (after several blocks of delay), the wet
/// signal's RMS should exceed the dry reference — proving the delay adds energy
/// to a sustained input.
///
/// Block math: delay = 50 ms = 2 205 samples ≈ 4.3 blocks of 512.
/// After 8 blocks the echo has overlapped with the direct signal for ≥3 blocks.
#[test]
fn chain_echo_adds_energy_to_sustained_tone() {
    let cutoff      = 8_000.0; // high cutoff — don't attenuate the test signal
    let signal_freq = 440.0;
    let delay_ms    = 50.0;
    let feedback    = 0.6_f32;

    // Dry reference RMS (one block, no processing).
    let mut osc_dry = Oscillator::new(WaveType::Sine, Frequency::new(signal_freq), SR);
    let mut dry_s: SignalStream<BLOCK> = SignalStream::silence();
    osc_dry.fill(&mut dry_s);
    let dry_rms = dry_s.rms();

    // Wet run through the echo plugin.
    let mut osc    = Oscillator::new(WaveType::Sine, Frequency::new(signal_freq), SR);
    let mut plugin = SimpleEchoEquivalent::new(cutoff, delay_ms, feedback, SR);

    let mut wet_rms = 0.0_f32;
    for i in 0..10 {
        let mut s: SignalStream<BLOCK> = SignalStream::silence();
        osc.fill(&mut s);
        plugin.process(&mut s);
        if i >= 6 { wet_rms = wet_rms.max(s.rms()); }
    }

    assert!(
        wet_rms > dry_rms,
        "Echo with fb={feedback} should add energy: wet_rms={wet_rms:.4} dry_rms={dry_rms:.4}"
    );
}

/// Running an impulse through the chain: the impulse passes the LP but its
/// echo (50 ms later) is attenuated by the LP if it carries high-frequency content.
/// Here we use a low-freq-neutral LP and verify timing of the echo.
#[test]
fn chain_impulse_echo_appears_at_correct_delay() {
    // Use a fake 1 kHz sample rate for integer sample arithmetic.
    let fake_sr    = 1_000.0_f32;
    let delay_ms   = 20.0; // 20 samples
    let delay_samp = 20_usize;
    let feedback   = 0.5_f32;
    let cutoff     = 400.0; // LP well above the signal (impulse is broadband, but we just check timing)

    // Large enough block to hold 2 echoes.
    let mut dl: DelayLine<256>  = DelayLine::new();
    let mut lp: BiquadFilter    = BiquadFilter::lowpass(Frequency::new(cutoff), fake_sr);
    dl.set_delay(Duration::from_ms(delay_ms), fake_sr);

    let mut buf: SignalStream<256> = SignalStream::silence();
    buf[0] = 1.0;

    // Apply delay then LP (mirrors the generated process() body).
    dl.process(&mut buf, Percentage::new(feedback));
    lp.process(&mut buf);

    // The direct impulse lands at sample 0. The LP smears it slightly but
    // it should remain dominant near position 0.
    let direct = buf[0];
    assert!(direct > 0.5, "Direct impulse should survive LP, got {direct}");

    // Echo energy should peak around `delay_samp`.
    let echo_region: f32 = buf.as_slice()[delay_samp - 2..=delay_samp + 2]
        .iter()
        .map(|s| s.abs())
        .sum();
    // Gap region between direct and echo should be quieter.
    let gap_region: f32 = buf.as_slice()[5..delay_samp - 3]
        .iter()
        .map(|s| s.abs())
        .sum();
    assert!(
        echo_region > gap_region,
        "Echo energy around sample {delay_samp} ({echo_region:.4}) should exceed gap ({gap_region:.4})"
    );
}

#[test]
fn chain_with_wavefolder_distorts_signal_as_expected() {
    let mut osc = Oscillator::new(WaveType::Sine, Frequency::new(440.0), SR);
    let mut buf: SignalStream<BLOCK> = SignalStream::silence();
    osc.fill(&mut buf);

    let shaper = Waveshaper { shape_kind: ShapeKind::Wavefolder };
    for s in buf.as_mut_slice() {
        *s = shaper.process_sample(*s);
    }

    let peak = buf.peak();
    assert!(
        peak > 0.9 && peak < 1.0,
        "Wavefolder should fold peaks back below 1.0, got {peak}"
    );

    let wavefolder = Waveshaper { shape_kind: ShapeKind::Wavefolder };
    let folded = wavefolder.process_sample(1.5);
    assert!(
        folded < 1.0,
        "Wavefolder should fold 1.5 back below 1.0, got {folded}"
    );
}