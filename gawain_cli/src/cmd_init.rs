use crate::error::CliError;
use gawain_compiler::codegen_helpers::sanitize_ident;
use std::fs;
use std::path::Path;

pub fn run(name: &str, rust: bool, gui: bool) -> Result<(), CliError> {
    let dir = Path::new(name);
    if dir.exists() {
        return Err(CliError::AlreadyExists(name.to_owned()));
    }

    let pascal_name = sanitize_ident(name);
    let snake_name  = to_snake_case(&pascal_name);

    fs::create_dir_all(dir)?;

    if rust {
        init_rust(dir, name, &pascal_name, &snake_name, gui)
    } else {
        init_gawain(dir, name, &pascal_name, &snake_name, gui)
    }
}

// ── GawainScript plugin scaffold ──────────────────────────────────────────────

fn init_gawain(dir: &Path, name: &str, pascal_name: &str, snake_name: &str, gui: bool) -> Result<(), CliError> {
    fs::write(dir.join("gawain.toml"), gawain_toml(pascal_name, gui))?;
    fs::write(dir.join("plugin.gawain"), plugin_gawain(pascal_name, gui))?;
    fs::write(dir.join(".gitignore"), GITIGNORE_GAWAIN)?;
    fs::write(dir.join("README.md"), readme(pascal_name, snake_name))?;
    fs::write(dir.join("run.sh"),   run_sh())?;
    fs::write(dir.join("run.ps1"),  run_ps1())?;
    write_dry_wav(dir)?;
    set_executable(dir.join("run.sh"))?;

    println!("Created GawainScript plugin '{name}' in ./{name}/");
    if gui {
        println!("  GUI scaffold included — edit the `gui` block in plugin.gawain");
    }
    println!("  Edit plugin.gawain, then: cd {name} && ./run.sh   (or .\\run.ps1 on Windows)");
    Ok(())
}

fn gawain_toml(pascal_name: &str, gui: bool) -> String {
    let gui_line = if gui {
        "\ngui               = \"plugin.gawain\""
    } else {
        ""
    };
    format!(
        r#"[plugin]
name    = "{pascal_name}"
author  = "Unknown"
version = "0.1.0"
entry   = "plugin.gawain"

[bundle]
block_size         = 128
max_delay_samples  = 192000
serde              = true{gui_line}
"#
    )
}

fn plugin_gawain(pascal_name: &str, gui: bool) -> String {
    let gui_block = if gui {
        format!(
            r#"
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

            knob feedback
                label: "Feedback"
                color: #f5a623
                curve: linear
                show_value: true

            knob tone
                label: "Tone"
                color: #e07020
                curve: logarithmic
                show_value: true

        panel "Monitor"

            spectrum_analyser
                fft_size: 1024
                min_db: -80
                max_db: 0
                color_scheme: fire

            level_meter
                channels: 2
                peak_hold: true
"#
        )
    } else {
        String::new()
    };

    format!(
        r#"meta
    name: {pascal_name}
    author: Unknown
    version: 0.1.0

params
    delay_time: 200ms  [10ms..1000ms step 10ms]
    feedback:   40%    [0%..95%  step 1%]
    tone:       4000Hz [200Hz..16000Hz step 100Hz]

process_unified(input)
    wet    = input.delay(delay_time, feedback)
    output = wet.lowpass(tone)
    return output
{gui_block}"#
    )
}

const GITIGNORE_GAWAIN: &str = ".gawain_build/\ndist/\n";

// ── Native Rust plugin scaffold ───────────────────────────────────────────────

fn init_rust(dir: &Path, name: &str, pascal_name: &str, snake_name: &str, gui: bool) -> Result<(), CliError> {
    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir)?;

    fs::write(dir.join("gawain.toml"), rust_gawain_toml(pascal_name, gui))?;
    fs::write(dir.join("Cargo.toml"), rust_cargo_toml(pascal_name, snake_name, gui))?;
    fs::write(src_dir.join("lib.rs"), rust_lib_rs(pascal_name))?;
    if gui {
        fs::write(dir.join("gui.gawain"), rust_gui_gawain(pascal_name))?;
    }
    fs::write(dir.join(".gitignore"), GITIGNORE_RUST)?;
    fs::write(dir.join("README.md"), readme(pascal_name, snake_name))?;
    fs::write(dir.join("run.sh"),   run_sh())?;
    fs::write(dir.join("run.ps1"),  run_ps1())?;
    write_dry_wav(dir)?;
    set_executable(dir.join("run.sh"))?;

    println!("Created native Rust plugin '{name}' in ./{name}/");
    if gui {
        println!("  GUI scaffold included — edit gui.gawain to customise the layout");
        println!("  Keep params in gui.gawain in sync with #[param] fields in src/lib.rs");
    }
    println!("  Edit src/lib.rs, then: cd {name} && ./run.sh   (or .\\run.ps1 on Windows)");
    Ok(())
}

fn rust_gawain_toml(pascal_name: &str, gui: bool) -> String {
    let gui_line = if gui {
        "\ngui         = \"gui.gawain\""
    } else {
        ""
    };
    format!(
        r#"[plugin]
name    = "{pascal_name}"
author  = "Unknown"
version = "0.1.0"

[bundle]
plugin_type = "rust"
block_size  = 128{gui_line}
"#
    )
}

fn rust_cargo_toml(_pascal_name: &str, snake_name: &str, gui: bool) -> String {
    let gui_dep = if gui {
        "\ngawain_gui   = { path = \"~/.gawain/sdk/gawain_gui\" }"
    } else {
        ""
    };
    format!(
        r#"[package]
name    = "{snake_name}"
version = "0.1.0"
edition = "2021"

[lib]
name       = "{snake_name}"
crate-type = ["cdylib", "rlib"]

[features]
c-abi = []

[dependencies]
gawain_core  = {{ path = "~/.gawain/sdk/gawain_core" }}
gawain_macro = {{ path = "~/.gawain/sdk/gawain_macro" }}{gui_dep}

[profile.release]
opt-level     = 3
lto           = true
codegen-units = 1
"#
    )
}

fn rust_gui_gawain(pascal_name: &str) -> String {
    // A minimal .gawain file carrying only the gui block.
    // The meta and params sections must mirror the #[param] fields in src/lib.rs
    // so the compiler can build a correct GuiSchema for the bridge.
    format!(
        r#"meta
    name: {pascal_name}
    author: Unknown
    version: 0.1.0

# Mirror the #[param] fields from src/lib.rs here so the GUI layout has
# access to the correct ranges, defaults and labels.
params
    cutoff:    4000Hz  [20Hz..20000Hz  step 1Hz]
    resonance: 0.707   [0.1..10.0      step 0.001]

gui
    theme: dark
    size: 480x280

    layout: split(horizontal)

        panel "Controls"
            width: 200

            knob cutoff
                label: "Cutoff"
                color: #4ecdc4
                curve: logarithmic
                show_value: true

            knob resonance
                label: "Resonance"
                color: #f5a623
                curve: linear
                show_value: true

        panel "Monitor"

            spectrum_analyser
                fft_size: 1024
                min_db: -80
                max_db: 0
                color_scheme: teal

            level_meter
                channels: 2
                peak_hold: true
"#
    )
}

fn rust_lib_rs(pascal_name: &str) -> String {
    format!(
        r#"use gawain_core::{{AudioProcessor, BiquadFilter, FilterType, Frequency, ProcessContext, SignalStream}};
use gawain_macro::gawain_plugin;

/// A simple resonant lowpass filter.
///
/// Replace the `audio_process` body with your own DSP logic.
/// Add more `pub cutoff: Param` fields for additional parameters.
/// Private fields hold DSP state and are not visible to the GUI.
#[gawain_plugin(block_size = 128, name = "{pascal_name}", version = "0.1.0")]
pub struct {pascal_name} {{
    #[param(min = 20.0, max = 20000.0, default = 4000.0, unit = "Hz", curve = "log", label = "Cutoff")]
    pub cutoff: gawain_core::Param,

    #[param(min = 0.1, max = 10.0, default = 0.707, unit = "none", label = "Resonance")]
    pub resonance: gawain_core::Param,

    // DSP state — not visible to the GUI
    #[state]
    filter: BiquadFilter,
    sample_rate: f32,
}}

impl {pascal_name} {{
    fn audio_process(&mut self, _ctx: &ProcessContext, stream: &mut SignalStream<128>) {{
        self.filter.update(
            FilterType::Lowpass,
            Frequency::new(self.cutoff.get()),
            self.resonance.get(),
            self.sample_rate,
        );
        self.filter.process(stream);
    }}
}}
"#
    )
}

const GITIGNORE_RUST: &str = "target/\ndist/\n";

// ── Shared helpers ────────────────────────────────────────────────────────────

fn readme(pascal_name: &str, snake_name: &str) -> String {
    format!(
        r#"# {pascal_name}

A Gawain audio plugin.

## Build

```sh
gawain bundle
```

Output: `dist/<target>/{snake_name}.so` (Linux) / `.dylib` (macOS) / `.dll` (Windows)

## C API

Once bundled, load the shared library and call:

- `gawain_create(sample_rate: f32) -> *mut GawainHandle`
- `gawain_process(handle, input: *const f32, output: *mut f32, frames: u32)`
- `gawain_set_param(handle, name: *const c_char, value: f32) -> u32`
- `gawain_destroy(handle)`
"#
    )
}

/// Convert PascalCase → snake_case.
pub fn to_snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

// ── Dev-mode runner scripts ───────────────────────────────────────────────────

fn run_sh() -> &'static str {
    r#"#!/usr/bin/env bash
# Dev helpers for this plugin.
#
# Audio-only test (no browser):
#   ./run.sh                          process dry.wav → out.wav with default params
#   ./run.sh --param delay_time=400   override a parameter
#   ./run.sh --list-params            list all parameters and exit
#
# GUI dev mode (opens browser, streams audio in real time):
#   ./run.sh gui
set -euo pipefail
if [[ "${1:-}" == "gui" ]]; then
  shift
  gawain dev --input dry.wav "$@"
else
  gawain run --input dry.wav --output out.wav "$@"
fi
"#
}

fn run_ps1() -> &'static str {
    r#"# Dev helpers for this plugin.
#
# Audio-only test (no browser):
#   .\run.ps1                          process dry.wav -> out.wav with default params
#   .\run.ps1 --param delay_time=400   override a parameter
#   .\run.ps1 --list-params            list all parameters and exit
#
# GUI dev mode (opens browser, streams audio in real time):
#   .\run.ps1 gui
param([switch]$gui, [Parameter(ValueFromRemainingArguments)]$rest)
if ($gui) {
  gawain dev --input dry.wav @rest
} else {
  gawain run --input dry.wav --output out.wav @rest
}
"#
}

#[cfg(unix)]
fn set_executable(path: impl AsRef<std::path::Path>) -> Result<(), CliError> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path.as_ref())?.permissions();
    perms.set_mode(perms.mode() | 0o111);
    fs::set_permissions(path.as_ref(), perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: impl AsRef<std::path::Path>) -> Result<(), CliError> {
    Ok(())
}

// ── Arpeggio dry.wav generator ────────────────────────────────────────────────

/// Write a C-major arpeggio WAV to `<dir>/dry.wav`.
/// C4–D4–E4–G4–A4–G4–E4–D4 repeated twice, 0.25 s per note, 44 100 Hz, mono f32.
fn write_dry_wav(dir: &Path) -> Result<(), CliError> {
    const SR:       u32   = 44_100;
    const NOTE_DUR: f32   = 0.25;           // seconds per note
    const FADE_OUT: f32   = 0.4;            // global fade-out at the end
    // C4 D4 E4 G4 A4 G4 E4 D4
    const FREQS: [f32; 8] = [261.63, 293.66, 329.63, 392.00, 440.00, 392.00, 329.63, 293.66];

    let loops       = 2u32;
    let total_notes = FREQS.len() as u32 * loops;
    let total_secs  = NOTE_DUR * total_notes as f32;
    let total_frames = (SR as f32 * total_secs) as usize;
    let fade_start   = ((total_secs - FADE_OUT) * SR as f32) as usize;

    let spec = hound::WavSpec {
        channels:        1,
        sample_rate:     SR,
        bits_per_sample: 32,
        sample_format:   hound::SampleFormat::Float,
    };

    let path = dir.join("dry.wav");
    let mut writer = hound::WavWriter::create(&path, spec)?;

    for i in 0..total_frames {
        let t     = i as f32 / SR as f32;
        let note  = (t / NOTE_DUR) as usize % FREQS.len();
        let freq  = FREQS[note];

        // Per-note envelope: sharp attack, gentle decay.
        let phase      = (t % NOTE_DUR) / NOTE_DUR;
        let note_env   = (phase * 20.0).min(1.0) * (1.0 - phase * 0.5);

        // Global fade-out.
        let global_env = if i >= fade_start {
            1.0 - (i - fade_start) as f32 / (total_frames - fade_start).max(1) as f32
        } else {
            1.0
        };

        let sample = (2.0 * std::f32::consts::PI * freq * t).sin()
            * note_env * global_env * 0.8;

        writer.write_sample(sample)?;
    }

    writer.finalize()?;
    Ok(())
}
