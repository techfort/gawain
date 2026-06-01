use crate::{
    cmd_init::to_snake_case,
    error::CliError,
    manifest::{Manifest, PluginType},
    sdk::find_sdk,
};
use gawain_compiler::{
    ast::{AudioUnit, Script},
    codegen::CodegenConfig,
    codegen_helpers::sanitize_ident,
    generate, parse,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub fn run(target: Option<&str>) -> Result<(), CliError> {
    let manifest = load_manifest()?;
    println!("Compiling {}…", manifest.plugin.name);

    match manifest.bundle.plugin_type {
        PluginType::Gawain => run_gawain(target, &manifest),
        PluginType::Rust   => run_rust(target, &manifest),
    }
}

// ── GawainScript plugin path ──────────────────────────────────────────────────

fn run_gawain(target: Option<&str>, manifest: &Manifest) -> Result<(), CliError> {
    let sdk_root  = find_sdk().ok_or(CliError::SdkNotFound)?;
    let core_path = sdk_root.join("gawain_core");

    let source = fs::read_to_string(&manifest.plugin.entry)
        .map_err(|_| CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Plugin entry file '{}' not found", manifest.plugin.entry),
        )))?;

    let script = parse(&source)?;

    let cfg = CodegenConfig {
        block_size:        manifest.bundle.block_size,
        max_delay_samples: manifest.bundle.max_delay_samples,
        serde:             manifest.bundle.serde,
    };

    let plugin_code = generate(&script, &cfg)?;
    let wrapper     = generate_c_wrapper(&script, cfg.block_size);
    let lib_rs      = format!("{plugin_code}\n{wrapper}");

    write_build_dir(&lib_rs, &core_path, manifest)?;
    run_cargo_build(target, ".gawain_build/Cargo.toml")?;
    copy_build_artifact(manifest, target, ".gawain_build")?;
    report_artifact(manifest, target)
}

// ── Native Rust plugin path ───────────────────────────────────────────────────

fn run_rust(target: Option<&str>, manifest: &Manifest) -> Result<(), CliError> {
    // Expect the project to already have Cargo.toml + src/lib.rs.
    // Build with the `c-abi` feature enabled so the proc macro emits the C ABI exports.
    if !Path::new("Cargo.toml").exists() {
        return Err(CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Native Rust plugin requires a Cargo.toml in the project directory",
        )));
    }

    let mut cmd = Command::new("cargo");
    cmd.arg("build").arg("--release").arg("--features").arg("c-abi");
    if let Some(t) = target {
        cmd.arg("--target").arg(t);
    }
    let status = cmd.status()?;
    if !status.success() {
        return Err(CliError::BuildFailed);
    }

    // Detect the library name from the project's Cargo.toml
    let cargo_toml = fs::read_to_string("Cargo.toml")?;
    let lib_name   = extract_lib_name(&cargo_toml, &manifest.plugin.name);

    copy_rust_artifact(manifest, target, &lib_name)?;
    report_artifact(manifest, target)
}

/// Extract `[lib] name` from a Cargo.toml string, falling back to the plugin name.
fn extract_lib_name(cargo_toml: &str, fallback: &str) -> String {
    // Very simple TOML line scan — avoids a full parse dependency here.
    let mut in_lib = false;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if t == "[lib]" { in_lib = true; continue; }
        if t.starts_with('[') { in_lib = false; }
        if in_lib {
            if let Some(rest) = t.strip_prefix("name") {
                if let Some(rest) = rest.trim_start().strip_prefix('=') {
                    let val = rest.trim().trim_matches('"').trim_matches('\'');
                    if !val.is_empty() { return val.to_owned(); }
                }
            }
        }
    }
    to_snake_case(&gawain_compiler::codegen_helpers::sanitize_ident(fallback))
}

fn copy_rust_artifact(manifest: &Manifest, target: Option<&str>, lib_name: &str) -> Result<(), CliError> {
    let triple     = resolve_triple(target)?;
    let ext        = dylib_ext(&triple);
    let snake_name = to_snake_case(&sanitize_ident(&manifest.plugin.name));

    let cargo_out = if let Some(t) = target {
        PathBuf::from(format!("target/{t}/release/lib{lib_name}.{ext}"))
    } else {
        PathBuf::from(format!("target/release/lib{lib_name}.{ext}"))
    };

    if !cargo_out.exists() {
        return Err(CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Expected artifact at {}", cargo_out.display()),
        )));
    }

    let dest_dir = PathBuf::from("dist").join(&triple);
    fs::create_dir_all(&dest_dir)?;
    fs::copy(&cargo_out, dest_dir.join(format!("{snake_name}.{ext}")))?;
    Ok(())
}

// ── Manifest ──────────────────────────────────────────────────────────────────

fn load_manifest() -> Result<Manifest, CliError> {
    let path = Path::new("gawain.toml");
    if !path.exists() {
        return Err(CliError::ManifestNotFound);
    }
    let content = fs::read_to_string(path)?;
    Ok(toml::from_str(&content)?)
}

// ── .gawain_build/ ────────────────────────────────────────────────────────────

fn write_build_dir(lib_rs: &str, core_path: &Path, manifest: &Manifest) -> Result<(), CliError> {
    let build_dir = Path::new(".gawain_build");
    let src_dir   = build_dir.join("src");
    fs::create_dir_all(&src_dir)?;
    fs::write(src_dir.join("lib.rs"), lib_rs)?;
    fs::write(build_dir.join("Cargo.toml"), build_cargo_toml(core_path, manifest))?;
    Ok(())
}

fn build_cargo_toml(core_path: &Path, manifest: &Manifest) -> String {
    let core_abs = core_path.canonicalize().unwrap_or_else(|_| core_path.to_path_buf());
    let serde_feature = if manifest.bundle.serde {
        "\n[features]\ndefault = [\"serde\"]\nserde   = [\"dep:serde\", \"gawain_core/serde\"]\n"
    } else {
        ""
    };
    let serde_dep = if manifest.bundle.serde {
        "\nserde = { version = \"1\", features = [\"derive\"], optional = true }"
    } else {
        ""
    };
    format!(
        r#"[package]
name    = "gawain_plugin_build"
version = "0.1.0"
edition = "2021"

[lib]
name       = "gawain_plugin"
crate-type = ["cdylib"]
{serde_feature}
[dependencies]
gawain_core = {{ path = "{core_abs}" }}{serde_dep}

[profile.release]
opt-level     = 3
lto           = true
codegen-units = 1
"#,
        core_abs = core_abs.display(),
    )
}

// ── C ABI wrapper codegen (GawainScript plugins only) ─────────────────────────

fn generate_c_wrapper(script: &Script, block_size: usize) -> String {
    let name        = sanitize_ident(&script.meta.name);
    let param_count = script.params.len();

    let set_param_arms: String = script.params.iter().map(|p| {
        let field = &p.name;
        let assignment = if p.unit == AudioUnit::Percent {
            format!("p.{field} = value / 100.0")
        } else {
            format!("p.{field} = value")
        };
        format!("        \"{field}\" => {{ {assignment}; 1 }}\n")
    }).collect();

    format!(
        r#"
// ── C ABI — generated by gawain bundle ──────────────────────────────────────
use std::ffi::CStr;
use std::os::raw::{{c_char, c_float, c_uint}};

const BLOCK_SIZE: usize = {block_size};

pub struct GawainHandle {{
    inner:       Box<{name}>,
    sample_rate: f32,
}}

#[no_mangle]
pub extern "C" fn gawain_create(sample_rate: c_float) -> *mut GawainHandle {{
    Box::into_raw(Box::new(GawainHandle {{
        inner:       Box::new({name}::with_defaults(sample_rate)),
        sample_rate,
    }}))
}}

#[no_mangle]
pub unsafe extern "C" fn gawain_destroy(h: *mut GawainHandle) {{
    if !h.is_null() {{ drop(Box::from_raw(h)); }}
}}

#[no_mangle]
pub unsafe extern "C" fn gawain_process(
    h:      *mut GawainHandle,
    input:  *const c_float,
    output: *mut c_float,
    frames: c_uint,
) {{
    if h.is_null() || input.is_null() || output.is_null() {{ return; }}
    let h      = &mut *h;
    let frames = frames as usize;
    let ctx    = ProcessContext::new(h.sample_rate, BLOCK_SIZE);
    let input  = std::slice::from_raw_parts(input, frames);
    let out    = std::slice::from_raw_parts_mut(output, frames);
    let mut offset = 0usize;
    while offset < frames {{
        let chunk = (frames - offset).min(BLOCK_SIZE);
        let mut block = SignalStream::<BLOCK_SIZE>::silence();
        block.as_mut_slice()[..chunk].copy_from_slice(&input[offset..offset + chunk]);
        <{name} as AudioProcessor<BLOCK_SIZE>>::process(&mut h.inner, &ctx, &mut block);
        out[offset..offset + chunk].copy_from_slice(&block.as_slice()[..chunk]);
        offset += chunk;
    }}
}}

#[no_mangle]
pub unsafe extern "C" fn gawain_set_param(
    h:     *mut GawainHandle,
    name:  *const c_char,
    value: c_float,
) -> c_uint {{
    if h.is_null() || name.is_null() {{ return 0; }}
    let h   = &mut *h;
    let key = CStr::from_ptr(name).to_str().unwrap_or("");
    let p   = h.inner.params_mut();
    match key {{
{set_param_arms}        _ => 0,
    }}
}}

#[no_mangle]
pub unsafe extern "C" fn gawain_param_count(_h: *const GawainHandle) -> c_uint {{
    {param_count}
}}
"#
    )
}

// ── Cargo invocation ──────────────────────────────────────────────────────────

fn run_cargo_build(target: Option<&str>, manifest_path: &str) -> Result<(), CliError> {
    let mut cmd = Command::new("cargo");
    cmd.arg("build").arg("--release")
       .arg("--manifest-path").arg(manifest_path);
    if let Some(t) = target { cmd.arg("--target").arg(t); }
    let status = cmd.status()?;
    if !status.success() { return Err(CliError::BuildFailed); }
    Ok(())
}

// ── Artifact copy ─────────────────────────────────────────────────────────────

fn copy_build_artifact(manifest: &Manifest, target: Option<&str>, build_dir: &str) -> Result<(), CliError> {
    let triple     = resolve_triple(target)?;
    let ext        = dylib_ext(&triple);
    let snake_name = to_snake_case(&sanitize_ident(&manifest.plugin.name));

    let cargo_out = if let Some(t) = target {
        PathBuf::from(format!("{build_dir}/target/{t}/release/libgawain_plugin.{ext}"))
    } else {
        PathBuf::from(format!("{build_dir}/target/release/libgawain_plugin.{ext}"))
    };

    if !cargo_out.exists() {
        return Err(CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Expected artifact at {}", cargo_out.display()),
        )));
    }

    let dest_dir = PathBuf::from("dist").join(&triple);
    fs::create_dir_all(&dest_dir)?;
    fs::copy(&cargo_out, dest_dir.join(format!("{snake_name}.{ext}")))?;
    Ok(())
}

fn report_artifact(manifest: &Manifest, target: Option<&str>) -> Result<(), CliError> {
    let triple     = resolve_triple(target)?;
    let ext        = dylib_ext(&triple);
    let snake_name = to_snake_case(&sanitize_ident(&manifest.plugin.name));
    println!("Built: dist/{triple}/{snake_name}.{ext}");
    Ok(())
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn resolve_triple(target: Option<&str>) -> Result<String, CliError> {
    if let Some(t) = target { return Ok(t.to_owned()); }
    let out  = Command::new("rustc").arg("-vV").output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(host) = line.strip_prefix("host: ") {
            return Ok(host.trim().to_owned());
        }
    }
    Ok("unknown".to_owned())
}

fn dylib_ext(triple: &str) -> &'static str {
    if triple.contains("windows") { "dll" }
    else if triple.contains("apple") || triple.contains("darwin") { "dylib" }
    else if triple.contains("wasm") { "wasm" }
    else { "so" }
}
