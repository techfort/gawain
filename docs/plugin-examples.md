# Plugin Examples

Six fully worked plugin definitions covering the range of effects you'll build with Gawain.  
Every example is in [`examples/plugins/`](../examples/plugins/) and can be parsed with:

```bash
cargo run -p gawain_compiler --example parse_plugins
```

---

## SpaceEcho — Vintage Tape Delay

**File:** [`space_echo.gawain`](../examples/plugins/space_echo.gawain)  
**Colour palette:** Warm amber `#f5a623`  
**GUI size:** 720 × 440 px

### What it does

A Roland RE-201-inspired tape delay. Signal flows through a pre-EQ (hi-pass to remove mud), a delay line with feedback, a hi-cut filter on the wet signal (tape degrades high frequencies each pass), and a dry/wet mix. The stereo path offsets the right channel's delay time by 8% for natural spread without a chorus effect.

### Key techniques

- **Dual stereo asymmetry** — `delay_time * 1.08` on the right channel
- **Tape EQ** — pre hi-pass + post hi-cut shapes the echo tail
- **LED digit display** — shows the exact delay time in ms

### Parameters

| Param | Range | Purpose |
|---|---|---|
| `delay_time` | 10 – 800 ms | Main echo timing |
| `feedback` | 0 – 95 % | Number of echoes before decay |
| `lo_cut` | 20 – 800 Hz | Low-end roll-off (tape rumble) |
| `hi_cut` | 800 – 18 000 Hz | High-end roll-off (tape saturation) |
| `flutter_rate` | 0.1 – 12 Hz | Wow & flutter LFO speed |
| `flutter_depth` | 0 – 40 % | Wow & flutter intensity |
| `saturation` | 0 – 100 % | Harmonic drive on wet signal |
| `dry_wet` | 0 – 100 % | Mix between dry and tape echo |

### DSP chain (unified path)

```
input → highpass(lo_cut) → delay(delay_time, feedback) → lowpass(hi_cut)
      → gain(saturation) → mix(dry_wet) → output
```

### GUI layout

```
split(horizontal)
├── panel "Delay"  (width: 300)
│   ├── section "Tape Head"
│   │   └── row [ knob delay_time (large) · knob feedback (large) ]
│   ├── section "Tone"
│   │   └── row [ knob lo_cut · knob hi_cut · knob saturation (small) ]
│   ├── section "Wow & Flutter"
│   │   └── row [ slider flutter_rate · slider flutter_depth ]
│   └── section "Mix"
│       └── row [ slider dry_wet · digit_display delay_time ]
└── panel "Analysis"
    ├── spectrum_analyser  (fire scheme, 160 px)
    ├── waveform           (rising-edge trigger, 90 px)
    └── row [ level_meter · analog_gauge feedback · digit_display hi_cut ]
```

---

## VibeFilter — Resonant Filter

**File:** [`vibe_filter.gawain`](../examples/plugins/vibe_filter.gawain)  
**Colour palette:** Organic green `#2ecc71`  
**GUI size:** 700 × 460 px

### What it does

An auto-wah and resonant filter with an XY pad as the primary control. The XY pad maps cutoff (X axis) and resonance (Y axis) simultaneously — drag to sweep the filter interactively. An envelope follower opens the filter as the signal gets louder; an LFO adds rhythmic modulation.

### Key techniques

- **XY pad** for two-parameter simultaneous control
- **Logarithmic curve** on the cutoff knob (musically even spacing)
- **Stepped parameter** `filter_type` mapped to a segmented radio widget
- **LCD-style digit displays** for exact Hz and Q readout

### Parameters

| Param | Range | Purpose |
|---|---|---|
| `cutoff` | 20 – 18 000 Hz | Filter cutoff frequency |
| `resonance` | 0 – 95 % | Filter Q / self-oscillation |
| `filter_type` | 0 – 3 | LP / HP / BP / Notch |
| `env_amount` | 0 – 100 % | Envelope follower depth |
| `env_attack` | 1 – 500 ms | Envelope attack time |
| `env_release` | 5 – 3 000 ms | Envelope release time |
| `lfo_rate` | 0.01 – 20 Hz | LFO speed |
| `lfo_depth` | 0 – 100 % | LFO modulation depth |
| `lfo_wave` | 0 – 3 | Sine / Tri / Square / Saw |
| `drive` | 0 – 100 % | Pre-filter harmonic saturation |
| `output_gain` | −18 – +6 dB | Output level trim |

### Notable: signed dB range

`output_gain` uses a signed range with a `+` prefix:

```
output_gain: 0   [-18dB..+6dB  step 0.5]
```

Both `−` and `+` prefixes are valid in Gawain-Script param ranges.

---

## AmpDrive — Tube Overdrive

**File:** [`amp_drive.gawain`](../examples/plugins/amp_drive.gawain)  
**Colour palette:** Hot orange `#ff6b35`  
**GUI size:** 760 × 480 px

### What it does

A three-channel tube amplifier emulation. Clean → Crunch → Lead channels selected by a tab radio widget. A classic bass/mid/treble/presence tonestack shapes the pre-drive signal. Cabinet simulation is a post-drive lowpass filter. A noise gate (threshold control) silences the output below a set level.

### Key techniques

- **Three-panel layout** — controls are wide (420 px), analysis is narrower
- **`oscilloscope` widget** — shows the waveform distortion in real time
- **Negative dB gate threshold** — `gate_thresh: -40 [-80dB..-10dB step 1]`
- **Multiple `toggle` styles** — `gate_on` and `cab_sim` use LED style

### Channel stepping

```
channel: 1   [0..2  step 1]   # 0=Clean 1=Crunch 2=Lead
```

Mapped to a `tabs` radio widget: clicking Clean / Crunch / Lead sends `param_change` with normalised values 0.0, 0.5, 1.0.

### DSP chain (unified path)

```
input → gain(input_gain)
      → highpass(250Hz) + lowpass(3000Hz) + highpass(2000Hz)   [tonestack]
      → gain(drive)                                              [drive stage]
      → highpass(cab_tone)                                       [presence]
      → lowpass(cab_tone)                                        [cabinet sim]
      → gain(output_gain) → output
```

---

## CosmicVerb — Shimmer Reverb

**File:** [`cosmic_verb.gawain`](../examples/plugins/cosmic_verb.gawain)  
**Colour palette:** Deep purple `#9b59b6`  
**GUI size:** 740 × 480 px

### What it does

An algorithmic reverb built from a four-tap early reflection network and a recirculating late-field delay. A shimmer layer extracts high frequencies from the late tail and feeds them back at a boosted level. A freeze toggle (infinite sustain) is implemented as a `toggle` control wired to the `freeze` boolean param.

### Key techniques

- **`phase_meter` widget** — the goniometer shows stereo correlation of the reverb tail
- **`freeze` toggle** — button style shows the plugin's state clearly
- **`rms: true` on level_meter** — shows RMS alongside peak for reverb tails
- **Long smoothing** on the spectrum (`0.88`) — appropriate for reverb (slow decay)

### Four-tap early reflection network

```
pre_delay(18ms) → er1(room * 30ms) + er2(room * 47ms)
                + er3(room * 71ms) + er4(room * 113ms)
```

The prime-number offsets (30, 47, 71, 113) avoid comb-filtering resonances.

### Shimmer chain

```
late_tail → highpass(shimmer_tone) → gain(shimmer) → mixed back into tail
```

This produces the characteristic "+1 octave" shimmer effect when shimmer depth is high.

---

## StereoTremolo — Vintage Optical Tremolo

**File:** [`stereo_tremolo.gawain`](../examples/plugins/stereo_tremolo.gawain)  
**Colour palette:** Electric teal `#1abc9c`  
**GUI size:** 680 × 440 px

### What it does

Classic amplitude modulation. An LFO (selectable waveshape) multiplies the signal gain. In stereo mode, the right channel's LFO is phase-offset by `stereo_phase` degrees — 0° is mono tremolo; 180° is full ping-pong panning.

### Key techniques

- **`radio wave` widget** — four waveform options (Sine / Tri / Square / Saw) in a segmented control
- **`skew` and `smooth` sliders** — shape the LFO waveform itself
- **`bypass` toggle with red** — visually distinct from the other controls

### Stereo phase offset

```
process_stereo(input_L, input_R)
    mod_L = input_L.gain(depth)
    mod_R = input_R.gain(depth * stereo_width)
    ...
```

In the generated code, `stereo_phase` would modulate the LFO phase offset between channels once the LFO primitive is implemented.

---

## PolyChorus — Six-Voice BBD Chorus

**File:** [`poly_chorus.gawain`](../examples/plugins/poly_chorus.gawain)  
**Colour palette:** Electric blue `#3498db` / ice scheme  
**GUI size:** 760 × 460 px

### What it does

A bucket-brigade device (BBD) style chorus. Six delay lines run at slightly different centre times, derived from prime multipliers of `delay_centre`. The prime ratios (×1.0, ×1.13, ×1.31, ×0.79, ×0.61, ×1.47) produce natural detuning without obvious comb-filter artefacts. In stereo mode, odd voices are routed left and even voices right.

### Key techniques

- **Six parallel delay lines** in one process block — each gets its own `DelayLine` state field in the generated struct
- **Ice colour scheme** on the spectrum — matches the cold, shimmering effect character
- **Phase meter** — shows the stereo width created by the voice distribution
- **`stepped: 7` on voices knob** — snaps to 2 – 8 discrete positions

### Prime delay multipliers

```
v1 = input.delay(delay_centre,           0%)   # × 1.00
v2 = input.delay(delay_centre * 1.13,   0%)   # × 1.13
v3 = input.delay(delay_centre * 1.31,   0%)   # × 1.31
v4 = input.delay(delay_centre * 0.79,   0%)   # × 0.79
v5 = input.delay(delay_centre * 0.61,   0%)   # × 0.61
v6 = input.delay(delay_centre * 1.47,   0%)   # × 1.47
```

The generated codegen emits six `DelayLine<MAX>` fields in the state struct, all boxed together in a single heap allocation.

---

## Writing your own

Start from the simplest template:

```
meta
    name: MyPlugin
    author: You
    version: 1.0.0

params
    amount: 50%  [0%..100%  step 1%]

process_unified(input)
    return input.gain(amount)
```

Then add parameters, extend the process block, and optionally add a `gui` block.  
The [Gawain-Script reference](gawain-script.md) has the full language spec;  
the [DSP Primitives reference](dsp-primitives.md) lists every available operation.
