use crate::error::CliError;
use gawain_compiler::codegen_helpers::sanitize_ident;
use std::fs;
use std::path::Path;

pub fn run(name: &str, rust: bool) -> Result<(), CliError> {
    let dir = Path::new(name);
    if dir.exists() {
        return Err(CliError::AlreadyExists(name.to_owned()));
    }

    let pascal_name = sanitize_ident(name);
    let snake_name  = to_snake_case(&pascal_name);

    fs::create_dir_all(dir)?;

    if rust {
        init_rust(dir, name, &pascal_name, &snake_name)
    } else {
        init_gawain(dir, name, &pascal_name, &snake_name)
    }
}

// ── GawainScript plugin scaffold ──────────────────────────────────────────────

fn init_gawain(dir: &Path, name: &str, pascal_name: &str, snake_name: &str) -> Result<(), CliError> {
    fs::write(dir.join("gawain.toml"), gawain_toml(pascal_name))?;
    fs::write(dir.join("plugin.gawain"), plugin_gawain(pascal_name))?;
    fs::write(dir.join(".gitignore"), GITIGNORE_GAWAIN)?;
    fs::write(dir.join("README.md"), readme(pascal_name, snake_name))?;

    println!("Created GawainScript plugin '{name}' in ./{name}/");
    println!("  Edit plugin.gawain, then run: cd {name} && gawain bundle");
    Ok(())
}

fn gawain_toml(pascal_name: &str) -> String {
    format!(
        r#"[plugin]
name    = "{pascal_name}"
author  = "Unknown"
version = "0.1.0"
entry   = "plugin.gawain"

[bundle]
block_size         = 128
max_delay_samples  = 192000
serde              = true
"#
    )
}

fn plugin_gawain(pascal_name: &str) -> String {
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
"#
    )
}

const GITIGNORE_GAWAIN: &str = ".gawain_build/\ndist/\n";

// ── Native Rust plugin scaffold ───────────────────────────────────────────────

fn init_rust(dir: &Path, name: &str, pascal_name: &str, snake_name: &str) -> Result<(), CliError> {
    let src_dir = dir.join("src");
    fs::create_dir_all(&src_dir)?;

    fs::write(dir.join("gawain.toml"), rust_gawain_toml(pascal_name))?;
    fs::write(dir.join("Cargo.toml"), rust_cargo_toml(pascal_name, snake_name))?;
    fs::write(src_dir.join("lib.rs"), rust_lib_rs(pascal_name))?;
    fs::write(dir.join(".gitignore"), GITIGNORE_RUST)?;
    fs::write(dir.join("README.md"), readme(pascal_name, snake_name))?;

    println!("Created native Rust plugin '{name}' in ./{name}/");
    println!("  Edit src/lib.rs, then run: cd {name} && gawain bundle");
    Ok(())
}

fn rust_gawain_toml(pascal_name: &str) -> String {
    format!(
        r#"[plugin]
name    = "{pascal_name}"
author  = "Unknown"
version = "0.1.0"

[bundle]
plugin_type = "rust"
block_size  = 128
"#
    )
}

fn rust_cargo_toml(pascal_name: &str, snake_name: &str) -> String {
    // Cargo.toml for a native Rust plugin.
    // The `c-abi` feature enables the #[gawain_plugin] macro to emit C ABI exports.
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
gawain_macro = {{ path = "~/.gawain/sdk/gawain_macro" }}

[profile.release]
opt-level     = 3
lto           = true
codegen-units = 1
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
