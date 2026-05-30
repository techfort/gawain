# DSP Primitives

Every method available on a stream inside a `process_unified` or `process_stereo` block.  
All operations are **zero-allocation** — state is pre-allocated in the plugin struct.

---

## Stream methods

### `.lowpass(cutoff)`

**Butterworth second-order lowpass filter.**  
Attenuates frequencies above `cutoff` at −12 dB/octave.  
At exactly `cutoff`, the signal is attenuated by −3 dB.

```
output = input.lowpass(cutoff)
```

| Argument | Type | Description |
|---|---|---|
| `cutoff` | Frequency (Hz) | −3 dB point |

**Common uses:** Tape simulation, de-esser, cabinet IR approximation.

**Generated state:** One `BiquadFilter` per call site — allocated once at init.

---

### `.highpass(cutoff)`

**Butterworth second-order highpass filter.**  
Attenuates frequencies below `cutoff` at −12 dB/octave.

```
no_dc    = input.highpass(20Hz)
presence = signal.highpass(3000Hz)
```

| Argument | Type | Description |
|---|---|---|
| `cutoff` | Frequency (Hz) | −3 dB point |

**Common uses:** DC removal, lo-cut / rumble filter, thinning the low end.

---

### `.delay(time, feedback)`

**Circular delay line with feedback.**  
Writes `input + delayed * feedback` into the buffer; outputs the result.  
Echoes decay geometrically: each repetition is `feedback` times the previous.

```
echo   = input.delay(delay_time, feedback)
reverb = dry.delay(room_size * 120ms, 72%)
```

| Argument | Type | Range | Description |
|---|---|---|---|
| `time` | Duration (ms) | 0 – `MAX_DELAY` | Delay time |
| `feedback` | Percentage | 0 % – < 100 % | Echo decay per pass |

> **Warning:** `feedback` ≥ 100% causes infinite or growing echoes. The codegen clamps to 99% in the generated struct's `update_params` method.

**Generated state:** One `DelayLine<MAX_SAMPLES>` per call site, boxed and heap-allocated once. `MAX_SAMPLES` is calculated from the param's declared maximum delay time.

**Fractional delay:** For sub-sample accuracy (pitch shifting, chorus), the generated code uses linear interpolation internally.

---

### `.gain(amount)`

**Multiply every sample by `amount`.**

```
driven  = input.gain(drive)        # drive = 0.0 – 1.0
quieter = signal.gain(0.5)
boosted = signal.gain(2.0)
```

| Argument | Type | Description |
|---|---|---|
| `amount` | Scalar | Linear gain multiplier |

> To convert dB to linear gain use the expression `10 ** (db / 20)` in the params arithmetic.

---

### `.mix(wet, wet_amount)`

**Linear crossfade between `self` (dry) and `wet`.**

```
output = input.mix(effected, dry_wet)     # dry_wet 0% = all dry, 100% = all wet
```

| Argument | Type | Description |
|---|---|---|
| `wet` | Stream | The processed signal to blend in |
| `wet_amount` | Percentage | 0 % = fully dry, 100 % = fully wet |

**Formula:** `output = dry * (1 - t) + wet * t` where `t = wet_amount / 100`.

---

## Planned primitives (next milestone)

These appear in the `.gawain` source and are parsed into the AST, but the
codegen currently emits a `// TODO` comment placeholder. Contributions welcome.

### `.saturate(amount)`

Soft-knee waveshaper (asymmetric tanh clipping).

```
crunchy = driven.saturate(drive)
```

### `.bandpass(centre, q)`

Second-order bandpass filter.

```
mid_range = signal.bandpass(1000Hz, 2.0)
```

### `.notch(centre, q)`

Second-order notch (band-reject) filter.

```
no_hum = signal.notch(50Hz, 10.0)
```

### `.pitch_shift(semitones)`

Pitch-shift via granular resynthesis or FFT phase vocoder.

```
shimmer = tail.pitch_shift(12)   # +1 octave
```

### `.compress(threshold, ratio, attack, release)`

Feed-forward RMS compressor.

```
levelled = bus.compress(-18dB, 4.0, 10ms, 200ms)
```

### `oscillator(wave, rate)`

Standalone LFO / audio-rate oscillator returning a stream.

```
lfo    = oscillator(Sine, lfo_rate)
output = input.gain(1.0 - lfo * depth)
```

---

## Utility stream operations (available on `SignalStream` in Rust)

These are available in generated Rust code and test helpers but are not yet
exposed as DSL method calls.

| Method | Description |
|---|---|
| `stream.peak()` | Peak absolute value across the block |
| `stream.rms()` | RMS amplitude |
| `stream.hard_clip()` | Clamp all samples to [−1, +1] |
| `stream.mix_add(other)` | Add another stream in-place |
| `stream.lerp_mix(other, t)` | Linear crossfade in-place |
| `stream.fill(value)` | Fill with a constant |
| `stream.zero()` | Silence the buffer |

---

## `gawain_core` types reference

These are the Rust types generated code imports from `gawain_core`:

| Type | Description |
|---|---|
| `SignalStream<const N: usize>` | Cache-aligned block of N f32 samples |
| `StereoStream<const N: usize>` | Paired left/right `SignalStream` |
| `BiquadFilter` | Direct-Form II transposed biquad; methods: `.process()`, `.update()`, `.reset()` |
| `DelayLine<const MAX: usize>` | Circular delay with fractional interpolation; `.process()`, `.tick()`, `.reset()` |
| `Oscillator` | Phase-accumulator oscillator; `.fill()`, `.mix_into()`, `.next_sample()` |
| `Frequency(f32)` | Hz wrapper with `.omega()`, `.period_samples()` |
| `Duration(f32)` | Millisecond wrapper with `.to_samples()` |
| `Percentage(f32)` | 0–1 wrapper (clamped) |
| `Decibels(f32)` | dB wrapper with `.to_linear()` |
| `WaveType` | `Sine`, `Square`, `Sawtooth`, `Triangle`, `Pulse { duty_cycle_percent }` |

---

## Real-time safety reference

| Allowed on audio thread | Not allowed on audio thread |
|---|---|
| Calling `.process()` or `.process_stereo()` | `Box::new()`, `Vec::push()`, any allocation |
| Reading `Atomic*` parameter values | Locking a `Mutex` or `RwLock` |
| Writing to `AnalysisBuffer` via `begin_write` / `end_write` | Blocking I/O or `println!` |
| Calling `spsc::Receiver::try_recv()` | `std::thread::sleep` |
| Arithmetic, comparisons, array indexing | `HashMap` or `String` operations |
