# Getting Started

This guide takes you from zero to a working audio plugin in five minutes.

---

## Prerequisites

| Tool | Version | Notes |
|---|---|---|
| Rust | ≥ 1.75 | `rustup show` |
| Node.js | ≥ 20 | For the React GUI (`gawain_ui`) |
| npm | ≥ 10 | Bundled with Node |

```bash
# Check your Rust version
rustc --version          # rustc 1.75+ required

# Clone the workspace
git clone https://github.com/gawain-audio/gawain
cd gawain
```

---

## 1. Write a plugin

Create `my_plugins/warmth.gawain`:

```
meta
    name: Warmth
    author: Your Name
    version: 1.0.0

params
    cutoff:   4000Hz  [200Hz..18000Hz  step 10Hz]
    drive:    30%     [0%..100%        step 1%]
    dry_wet:  60%     [0%..100%        step 1%]

process_unified(input)
    driven  = input.gain(drive)
    warmed  = driven.lowpass(cutoff)
    output  = input.mix(warmed, dry_wet)
    return output

process_stereo(input_L, input_R)
    driven_L = input_L.gain(drive)
    driven_R = input_R.gain(drive)
    out_L    = input_L.mix(driven_L.lowpass(cutoff), dry_wet)
    out_R    = input_R.mix(driven_R.lowpass(cutoff), dry_wet)
    return out_L, out_R
```

That's a complete plugin. Three parameters, two process paths, done.

---

## 2. Parse and inspect it

```bash
cargo run -p gawain_compiler --example parse_plugins
```

You'll see a table of every parameter with its range, the number of DSP statements in each process block, and the number of lines of Rust the codegen produced.

---

## 3. Generate Rust code

```rust
// build.rs  (or any Rust binary)
use gawain_compiler::{parse, generate, CodegenConfig};

fn main() {
    let src    = std::fs::read_to_string("my_plugins/warmth.gawain").unwrap();
    let ast    = parse(&src).expect("parse error");
    let code   = generate(&ast, &CodegenConfig::default()).expect("codegen error");

    std::fs::write("src/warmth_plugin.rs", code).unwrap();
}
```

Or use the compile-time macro — no build.rs required:

```rust
// src/lib.rs
use gawain_macro::gawain_dsp;

gawain_dsp!(file = "my_plugins/warmth.gawain");

fn main() {
    let mut plugin = Warmth::with_defaults(44_100.0);
    // plugin is a zero-allocation AudioProcessor<128>
}
```

---

## 4. Use the plugin in Rust

The generated code is a self-contained struct that implements `gawain_core::AudioProcessor<N>` and `StereoProcessor<N>`.

```rust
use gawain_core::{AudioProcessor, ProcessContext, SignalStream};

// 44.1 kHz, 128-sample blocks
let ctx    = ProcessContext::new(44_100.0, 128);
let mut plugin = Warmth::with_defaults(44_100.0);

// Change a parameter at any time from the control thread.
plugin.params_mut().cutoff = 2000.0;

// Process one block (zero allocation).
let mut block: SignalStream<128> = SignalStream::silence();
// … fill block with samples from your host …
plugin.process(&mut ctx, &mut block);
// … read back processed samples …
```

---

## 5. Add a GUI (optional)

Append a `gui` block to the same `.gawain` file:

```
gui
    theme: dark
    size: 560x320

    layout: split(horizontal)

        panel "Controls"
            width: 200

            knob cutoff
                label: "Cutoff"
                color: #f5a623
                curve: logarithmic
                show_value: true

            knob drive
                label: "Drive"
                color: #e07020

            slider dry_wet
                label: "Dry / Wet"
                orientation: horizontal
                color: #f5a623

        panel "Monitor"

            spectrum_analyser
                fft_size: 1024
                min_db: -80
                max_db: 0
                color_scheme: fire

            level_meter
                channels: 2
                peak_hold: true
```

Start the GUI dev server:

```bash
cd gawain_ui
npm install
npm run dev          # → http://localhost:5173
```

Open the browser. You'll see the plugin's controls backed by mock data.  
For a live connection, the Rust host opens a WebSocket on `ws://localhost:9001` and the React app connects automatically.

---

## Project layout recommendation

```
my-plugin/
├── Cargo.toml
├── plugin.gawain          ← single source of truth
├── build.rs               ← calls gawain_compiler to emit src/plugin_gen.rs
└── src/
    ├── lib.rs             ← includes plugin_gen.rs, wires up CLAP/VST3 host
    └── plugin_gen.rs      ← generated (do not edit by hand)
```

---

## Next steps

- [Gawain-Script Reference](gawain-script.md) — full language syntax
- [DSP Primitives](dsp-primitives.md) — every built-in operation
- [GUI Reference](gui-reference.md) — every widget and layout option
- [Running Plugins](running-plugins.md) — CLAP, VST3, WASM, headless
