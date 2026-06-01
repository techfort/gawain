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

Either type can include a GUI scaffold:

```bash
gawain init --gui my-plugin           # GawainScript + GUI
gawain init --rust --gui my-plugin    # Rust + GUI
```

See [Which type should I use?](#which-type-should-i-use) and [Adding a GUI](#adding-a-gui) below.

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

## Adding a GUI

Pass `--gui` to `gawain init` to include a GUI scaffold alongside your DSP code.

### GawainScript + GUI

The `gui` block is added at the bottom of `plugin.gawain`. It defines the control layout using the same DSL as the DSP code — no separate file needed.

```
gui
    theme: dark
    size: 560x320

    layout: split(horizontal)

        panel "Controls"
            width: 200
            knob delay_time
                label: "Delay"
                color: #4ecdc4
                curve: linear
                show_value: true
            ...

        panel "Monitor"
            spectrum_analyser
                fft_size: 1024
                min_db: -80
                max_db: 0
                color_scheme: fire
```

The `gawain.toml` is updated automatically with `gui = "plugin.gawain"` so the bundler knows where to read the layout from.

For a full reference of every widget and layout option see [GUI Reference](gui-reference.md).

### Rust + GUI

A separate `gui.gawain` file is added alongside your `src/lib.rs`. It contains a `meta` + `params` + `gui` block. The `params` section must mirror your `#[param]` fields so the layout has access to the correct ranges and labels.

```
my-plugin/
├── gawain.toml       ← gui = "gui.gawain" added automatically
├── Cargo.toml        ← gawain_gui dependency added
├── gui.gawain        ← GUI layout (edit this to customise controls)
└── src/
    └── lib.rs        ← DSP code with #[gawain_plugin]
```

Keep `gui.gawain` in sync with `src/lib.rs` — if you rename or add a `#[param]` field, update the `params` block in `gui.gawain` to match.

### Developing the GUI

The GUI is a React app that connects to the plugin over WebSocket. During development, run the dev server from the Gawain workspace:

```bash
cd /path/to/gawain/gawain_ui
npm run dev    # → http://localhost:5173
```

The app reads the `GuiSchema` from the plugin bridge on connect and renders your layout automatically. Hot-reload is supported — edit the `gui` block and rebundle to see changes.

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

## Dev mode (audio-only)

Test your plugin without bundling, from inside the plugin directory:

```bash
gawain run                        # process dry.wav → out.wav
gawain run --param feedback=60    # override a parameter
gawain run --list-params          # list parameters and exit
gawain run --input other.wav --output result.wav
```

For GawainScript plugins this runs through the interpreter — no Rust compilation. For Rust plugins it does a fast debug build (`cargo build`, no LTO).

The generated `run.sh` / `run.ps1` scripts wrap this with sensible defaults.

## Dev mode (GUI)

Stream processed audio to a browser in real time and adjust parameters with live controls:

```bash
gawain dev                        # opens http://localhost:7373, streams to WS :7374
gawain dev --input other.wav      # use a different source file
gawain dev --http-port 8080 --ws-port 8081
```

Or via the scaffold scripts:

```bash
./run.sh gui       # Linux / macOS
.\run.ps1 -gui     # Windows
```

The dev UI is a self-contained HTML page served at `http://localhost:7373`. It renders a slider for each plugin parameter and plays the looped audio through the browser's Web Audio API — no native audio driver needed.

**Adjusting parameters:** move a slider and the change is applied to the DSP on the next audio block (~46 ms).

**Custom UI:** the page at `:7373` is a starting point. You can replace it entirely — any HTML page that connects to `ws://localhost:7374` gets the same protocol:

| Direction | Format | Payload |
|---|---|---|
| Server → browser | JSON text | `{"type":"schema","plugin":"…","params":[{"id":"…","label":"…","unit":"…","min":…,"max":…,"default":…,"value":…}]}` |
| Server → browser | Binary frame | Raw mono `float32` LE samples at 44 100 Hz, 2048 samples per frame |
| Browser → server | JSON text | `{"type":"param_change","id":"…","value":…}` — value in the same units as the schema |

## Command reference

```
gawain init <name>                  Scaffold a new GawainScript plugin
gawain init --rust <name>           Scaffold a new native Rust plugin
gawain init --gui <name>            GawainScript plugin with GUI scaffold
gawain init --rust --gui <name>     Native Rust plugin with GUI scaffold
gawain run                          Audio-only dev test (no bundle required)
gawain run --list-params            List plugin parameters
gawain dev                          GUI dev mode — browser + real-time audio
gawain dev --http-port N            Override HTTP port (default 7373)
gawain dev --ws-port N              Override WS port (default 7374)
gawain bundle                       Build the plugin in the current directory
gawain bundle --target <triple>     Cross-compile to a specific target
gawain install                      (Re)deploy the SDK to ~/.gawain/sdk/
gawain --help                       Show help
gawain <subcommand> --help          Show help for a specific subcommand
```
