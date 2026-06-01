# Gawain CLI & SDK

The `gawain` command-line tool is how you create, build, and ship plugins from any directory on your machine. You don't need to work inside the Gawain source tree.

---

## Installation

Run this once from inside the Gawain source repo. It installs the `gawain` binary and copies the SDK to `~/.gawain/sdk/`.

```bash
# With mise (recommended)
mise run install

# Without mise
cargo install --path gawain_cli --locked
gawain install
```

Verify:

```bash
gawain --version
```

You only need to re-run this when you update the Gawain source.

---

## Creating a plugin

```bash
gawain init my-plugin
```

Creates `./my-plugin/` with everything you need to start writing DSP code.

By default this scaffolds a **GawainScript** plugin — a text-based DSP language designed to be writable without knowing Rust. If you'd rather write the DSP in Rust directly:

```bash
gawain init --rust my-plugin
```

See [Which type should I use?](#which-type-should-i-use) below.

---

## Building a plugin

From inside your plugin directory:

```bash
cd my-plugin
gawain bundle
```

The compiled shared library lands in `dist/<target-triple>/` — ready to load from a DAW, a headless host, or another language via its C API.

To cross-compile, pass a Rust target triple:

```bash
gawain bundle --target wasm32-unknown-unknown
gawain bundle --target x86_64-pc-windows-gnu
```

---

## GawainScript plugins

GawainScript is a declarative DSP language. You describe what you want — the compiler takes care of memory layout, sample-accurate parameter interpolation, and real-time safety.

### Project layout

```
my-plugin/
├── gawain.toml      ← manifest (name, author, version, build settings)
└── plugin.gawain    ← your DSP code
```

### plugin.gawain

```
meta
    name:    MyDelay
    author:  Your Name
    version: 0.1.0

params
    delay_time:  200ms   [10ms..1000ms  step 10ms]
    feedback:    40%     [0%..95%       step 1%]
    tone:        4000Hz  [200Hz..16000Hz step 100Hz]

process_unified(input)
    wet    = input.delay(delay_time, feedback)
    output = wet.lowpass(tone)
    return output
```

The `process_unified` block processes a mono stream. Add `process_stereo(input_L, input_R)` for true stereo.

For a full reference of every built-in DSP operation see [DSP Primitives](dsp-primitives.md). For the complete language syntax see [Gawain-Script Reference](gawain-script.md).

### gawain.toml

```toml
[plugin]
name    = "MyDelay"
author  = "Your Name"
version = "0.1.0"
entry   = "plugin.gawain"    # path to your .gawain file

[bundle]
block_size         = 128     # samples per processing block
max_delay_samples  = 192000  # maximum delay line length (192 000 ≈ 4 s at 48 kHz)
serde              = true    # include state serialisation (JSON preset support)
```

---

## Native Rust plugins

For plugins that need custom algorithms not covered by GawainScript, external crate dependencies, or more control over state management.

### Project layout

```
my-plugin/
├── gawain.toml      ← manifest
├── Cargo.toml       ← standard Rust crate config
└── src/
    └── lib.rs       ← your DSP code
```

### gawain.toml

```toml
[plugin]
name    = "MyFilter"
author  = "Your Name"
version = "0.1.0"

[bundle]
plugin_type = "rust"
block_size  = 128
```

### src/lib.rs

```rust
use gawain_core::{AudioProcessor, BiquadFilter, FilterType, Frequency, ProcessContext, SignalStream};
use gawain_macro::gawain_plugin;

#[gawain_plugin(block_size = 128, name = "MyFilter", version = "0.1.0")]
pub struct MyFilter {
    // Parameters — exposed to the host and accessible via gawain_set_param().
    #[param(min = 20.0, max = 20000.0, default = 4000.0, unit = "Hz", curve = "log", label = "Cutoff")]
    pub cutoff: gawain_core::Param,

    #[param(min = 0.1, max = 10.0, default = 0.707, unit = "none", label = "Resonance")]
    pub resonance: gawain_core::Param,

    // DSP state — private, not serialised, not visible to the host.
    #[state]
    filter: BiquadFilter,
    sample_rate: f32,
}

impl MyFilter {
    fn audio_process(&mut self, _ctx: &ProcessContext, stream: &mut SignalStream<128>) {
        self.filter.update(
            FilterType::Lowpass,
            Frequency::new(self.cutoff.get()),
            self.resonance.get(),
            self.sample_rate,
        );
        self.filter.process(stream);
    }
}
```

The `#[gawain_plugin]` macro generates everything the host needs: parameter accessors, state initialisation, and the C ABI exports. You only write the DSP logic.

### Adding dependencies

Your plugin's `Cargo.toml` can depend on any crate on crates.io:

```toml
[dependencies]
gawain_core  = { path = "~/.gawain/sdk/gawain_core" }
gawain_macro = { path = "~/.gawain/sdk/gawain_macro" }
realfft      = "3"
```

---

## Which type should I use?

| | GawainScript | Native Rust |
|---|---|---|
| **Best for** | Standard DSP chains — filters, delays, dynamics, modulation | Custom algorithms, external crates, complex state machines |
| **Code to write** | `plugin.gawain` only | `src/lib.rs` + `Cargo.toml` |
| **Rust knowledge required** | None | Yes |
| **Real-time safe** | Guaranteed by the compiler | Your responsibility (no alloc in `audio_process`) |
| **Scaffold command** | `gawain init <name>` | `gawain init --rust <name>` |

---

## The C API

Both plugin types emit the same C ABI, so you can load them from any language that can call into a shared library.

```c
// Create an instance at a given sample rate.
void* gawain_create(float sample_rate);

// Process a block of audio in-place.
// `input` and `output` are interleaved float32 arrays of length `frames`.
void gawain_process(void* handle, const float* input, float* output, unsigned int frames);

// Set a named parameter. Returns 1 on success, 0 if the name is unknown.
unsigned int gawain_set_param(void* handle, const char* name, float value);

// Number of parameters this plugin exposes.
unsigned int gawain_param_count(const void* handle);

// Free the instance.
void gawain_destroy(void* handle);
```

---

## SDK management

The SDK is a standalone copy of `gawain_core` installed at `~/.gawain/sdk/gawain_core/`. Plugin projects reference it via that path so they build without needing the full Gawain source tree.

```bash
# (Re)install the SDK after pulling Gawain updates
gawain install
```

If you need to point a plugin at a different SDK location, set the environment variable:

```bash
GAWAIN_SDK_PATH=/path/to/gawain/workspace gawain bundle
```

---

## Command reference

```
gawain init <name>             Scaffold a new GawainScript plugin
gawain init --rust <name>      Scaffold a new native Rust plugin
gawain bundle                  Build the plugin in the current directory
gawain bundle --target <triple>  Cross-compile to a specific target
gawain install                 (Re)deploy the SDK to ~/.gawain/sdk/
gawain --help                  Show help
gawain <subcommand> --help     Show help for a specific subcommand
```
