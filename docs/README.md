# Gawain

**Gawain** is a next-generation, safety-first DSP audio framework written in Rust.  
It ships a text-based language — **Gawain-Script** — that lets audio engineers describe plugins without writing Rust.

---

## Core promises

| Guarantee | How it's enforced |
|---|---|
| No allocations on the audio thread | `#[no_std]`-compatible core; `DelayLine`, `BiquadFilter`, and all primitives are pre-allocated at init time |
| No locks on the audio thread | Parameter changes travel over a lock-free SPSC ring buffer |
| No torn reads for the GUI | Analysis data (FFT, waveform, levels) moves through a seqlock `AnalysisBuffer` |
| Full state serialisation | Every parameter implements `serde`; the plugin's entire state serialises to JSON or MessagePack |

---

## Architecture at a glance

```
┌─────────────────────────────────────────────────────────────────┐
│                         .gawain file                            │
│  meta · params · process_unified · process_stereo · gui         │
└────────────────────────┬────────────────────────────────────────┘
                         │  gawain_compiler::parse()
                         ▼
               ┌─────────────────┐
               │  Script (AST)   │
               └────────┬────────┘
                        │  gawain_compiler::generate()
                        ▼
             ┌───────────────────────┐
             │  Rust source (struct) │   ← zero-allocation process loop
             └───────────────────────┘

                   Runtime topology
┌──────────────┐  JSON/WS  ┌─────────────┐  SPSC  ┌───────────────┐
│  React GUI   │◄─────────►│  GuiBridge  │───────►│  DSP Thread   │
│  (WebView /  │           │ (ctrl thrd) │        │ (audio thread)│
│   Browser)   │           └─────────────┘        └───────┬───────┘
└──────┬───────┘                                          │ seqlock
       │  SharedArrayBuffer (60 fps)                      ▼
       └─────────────────────────────────────── AnalysisBuffer
```

---

## Workspace crates

| Crate | Role |
|---|---|
| [`gawain_core`](../gawain_core) | Real-time-safe DSP primitives: `SignalStream`, `BiquadFilter`, `DelayLine`, `Oscillator`, lock-free SPSC |
| [`gawain_compiler`](../gawain_compiler) | Gawain-Script lexer → parser → AST → Rust codegen; GUI DSL parser |
| [`gawain_macro`](../gawain_macro) | `gawain_dsp!` and `#[gawain_dsp_attr]` proc macros |
| [`gawain_gui`](../gawain_gui) | GUI bridge, seqlock `AnalysisBuffer`, `GuiSchema` JSON serialisation |
| [`gawain_ui`](../gawain_ui) | React 18 + TypeScript component library (Knob, Slider, SpectrumAnalyser, …) |

---

## Example plugins

| File | What it demonstrates |
|---|---|
| [`space_echo.gawain`](../examples/plugins/space_echo.gawain) | Tape delay — dual stereo paths, flutter LFO, tape EQ |
| [`vibe_filter.gawain`](../examples/plugins/vibe_filter.gawain) | Resonant filter — XY pad, envelope follower, LFO |
| [`amp_drive.gawain`](../examples/plugins/amp_drive.gawain) | Tube overdrive — three-channel, tonestack, oscilloscope GUI |
| [`cosmic_verb.gawain`](../examples/plugins/cosmic_verb.gawain) | Shimmer reverb — multi-tap network, freeze toggle, phase meter |
| [`stereo_tremolo.gawain`](../examples/plugins/stereo_tremolo.gawain) | Tremolo — LFO waveshape radio, stereo phase offset |
| [`poly_chorus.gawain`](../examples/plugins/poly_chorus.gawain) | BBD chorus — six prime-spaced voices, ice-scheme spectrum |

---

## Documentation

| Document | Contents |
|---|---|
| [CLI & SDK](cli.md) | Install the toolchain, create and build plugins from any directory |
| [Getting Started](getting-started.md) | Workspace-level guide — parse, codegen, use the macro directly |
| [Gawain-Script Reference](gawain-script.md) | Full language syntax — params, process blocks, operators, units |
| [DSP Primitives](dsp-primitives.md) | Every built-in DSP operation with worked examples |
| [GUI Reference](gui-reference.md) | GUI DSL — all widgets, layout system, theming |
| [Running Plugins](running-plugins.md) | DAW (CLAP/VST3), headless (Greenknight), browser (JackDAW) |
