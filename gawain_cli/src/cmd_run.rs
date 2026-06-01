use crate::{
    error::CliError,
    manifest::{Manifest, PluginType},
};
use gawain_compiler::{parse, PluginInterpreter};
use std::{fs, path::Path, process::Command};

pub fn run(
    input:       Option<&str>,
    output:      Option<&str>,
    raw_params:  &[String],
    list_params: bool,
    info:        bool,
) -> Result<(), CliError> {
    let manifest = load_manifest()?;

    match manifest.bundle.plugin_type {
        PluginType::Gawain => run_gawain(&manifest, input, output, raw_params, list_params, info),
        PluginType::Rust   => run_rust(list_params, info),
    }
}

// ── GawainScript path ─────────────────────────────────────────────────────────

fn run_gawain(
    manifest:    &Manifest,
    input:       Option<&str>,
    output:      Option<&str>,
    raw_params:  &[String],
    list_params: bool,
    info:        bool,
) -> Result<(), CliError> {
    let src = fs::read_to_string(&manifest.plugin.entry)
        .map_err(|e| CliError::Other(format!(
            "Cannot read '{}': {e}", manifest.plugin.entry
        )))?;

    let script = parse(&src)?;

    if list_params {
        let dummy = PluginInterpreter::new(script, 44_100.0);
        println!("\n  {} — parameters\n", dummy.plugin_name());
        println!("  {:<18} {:>10}   {}", "Name", "Default", "Range");
        println!("  {}", "─".repeat(60));
        for p in dummy.param_schema() {
            let unit = p.unit.as_str();
            println!(
                "  {:<18} {:>10}   [{}{unit} .. {}{unit}]",
                p.name,
                format!("{}{unit}", p.default.number),
                p.min.number,
                p.max.number,
            );
        }
        println!();
        return Ok(());
    }

    if info {
        println!("\n  Plugin:  {}", script.meta.name);
        println!("  Author:  {}", script.meta.author);
        println!("  Version: {}", script.meta.version);
        println!("  Params:  {}", script.params.len());
        println!("  GUI:     {}", script.gui.is_some());
        println!();
        return Ok(());
    }

    let input_path  = input.unwrap_or("dry.wav");
    let output_path = output.unwrap_or("out.wav");

    let mut reader = hound::WavReader::open(input_path)
        .map_err(|e| CliError::Other(format!("Cannot open '{input_path}': {e}")))?;

    let spec        = reader.spec();
    let sample_rate = spec.sample_rate as f32;
    let channels    = spec.channels as usize;

    println!("  Plugin : {}", script.meta.name);
    println!("  Input  : {input_path} ({} Hz, {} ch)", spec.sample_rate, channels);
    println!("  Output : {output_path}");

    let mut plugin = PluginInterpreter::new(script, sample_rate);

    for kv in raw_params {
        let (name, value) = parse_param(kv)?;
        if !plugin.set_param(&name, value) {
            eprintln!("  Warning: unknown parameter '{name}' — ignored");
        } else {
            println!("  Param  : {name} = {value}");
        }
    }

    let samples_f = read_wav_samples(&mut reader, spec.sample_format, spec.bits_per_sample);
    let total_frames = samples_f.len() / channels;
    println!("  Frames : {total_frames}");

    let out_f = if channels == 2 {
        process_stereo(&mut plugin, &samples_f)
    } else {
        process_mono(&mut plugin, &samples_f, channels)
    };

    let out_spec = hound::WavSpec {
        channels:        spec.channels,
        sample_rate:     spec.sample_rate,
        bits_per_sample: 32,
        sample_format:   hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(output_path, out_spec)?;
    for &s in &out_f {
        writer.write_sample(s)?;
    }
    writer.finalize()?;

    let out_peak = out_f.iter().cloned().map(f32::abs).fold(0.0_f32, f32::max);
    println!("  Done.  Peak: {:.4} ({:.1} dBFS)",
        out_peak, 20.0 * out_peak.max(1e-9_f32).log10());

    Ok(())
}

// ── Rust plugin path ──────────────────────────────────────────────────────────

fn run_rust(list_params: bool, info: bool) -> Result<(), CliError> {
    if list_params || info {
        return Err(CliError::Other(
            "--list-params / --info are not supported for Rust plugins\n\
             Use `cargo run` or inspect src/lib.rs directly.".into()
        ));
    }

    if !Path::new("Cargo.toml").exists() {
        return Err(CliError::Other(
            "No Cargo.toml found — is this a Rust plugin directory?".into()
        ));
    }

    println!("Building Rust plugin (debug)…");
    let status = Command::new("cargo")
        .args(["build", "--features", "c-abi"])
        .status()?;

    if !status.success() {
        return Err(CliError::BuildFailed);
    }

    println!("Build succeeded.");
    println!("  The plugin is in target/debug/ — load it via its C ABI or");
    println!("  use `gawain bundle` to produce a release artifact in dist/.");
    Ok(())
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn load_manifest() -> Result<Manifest, CliError> {
    let path = Path::new("gawain.toml");
    if !path.exists() {
        return Err(CliError::ManifestNotFound);
    }
    let content = fs::read_to_string(path)?;
    Ok(toml::from_str(&content)?)
}

fn parse_param(kv: &str) -> Result<(String, f32), CliError> {
    let mut parts = kv.splitn(2, '=');
    let name  = parts.next().unwrap_or("").trim().to_owned();
    let value = parts.next()
        .ok_or_else(|| CliError::Other(format!("--param '{kv}': expected name=value")))?
        .trim()
        .parse::<f32>()
        .map_err(|_| CliError::Other(format!("--param '{kv}': value is not a number")))?;
    Ok((name, value))
}

fn read_wav_samples(
    reader: &mut hound::WavReader<std::io::BufReader<std::fs::File>>,
    fmt:    hound::SampleFormat,
    bits:   u16,
) -> Vec<f32> {
    let scale = match bits {
        8  => i8::MAX  as f32,
        16 => i16::MAX as f32,
        24 => 8_388_607.0_f32,
        _  => i32::MAX as f32,
    };
    match fmt {
        hound::SampleFormat::Float => reader.samples::<f32>()
            .map(|s| s.unwrap_or(0.0))
            .collect(),
        hound::SampleFormat::Int   => reader.samples::<i32>()
            .map(|s| s.unwrap_or(0) as f32 / scale)
            .collect(),
    }
}

fn process_mono(plugin: &mut PluginInterpreter, samples: &[f32], channels: usize) -> Vec<f32> {
    let frames: Vec<f32> = if channels == 1 {
        samples.to_vec()
    } else {
        samples.chunks(channels)
            .map(|ch| ch.iter().sum::<f32>() / channels as f32)
            .collect()
    };

    const BLOCK: usize = 512;
    let mut out = Vec::with_capacity(frames.len());
    for chunk in frames.chunks(BLOCK) {
        let mut buf = chunk.to_vec();
        buf.resize(BLOCK, 0.0);
        plugin.process_unified(&mut buf);
        out.extend_from_slice(&buf[..chunk.len()]);
    }

    if channels == 1 {
        out
    } else {
        out.iter().flat_map(|&s| vec![s; channels]).collect()
    }
}

fn process_stereo(plugin: &mut PluginInterpreter, samples: &[f32]) -> Vec<f32> {
    let n = samples.len() / 2;
    let mut left  = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for pair in samples.chunks(2) {
        left.push(pair[0]);
        right.push(*pair.get(1).unwrap_or(&pair[0]));
    }

    const BLOCK: usize = 512;
    let mut out_l = Vec::with_capacity(n);
    let mut out_r = Vec::with_capacity(n);
    for (lc, rc) in left.chunks(BLOCK).zip(right.chunks(BLOCK)) {
        let mut lb = lc.to_vec(); lb.resize(BLOCK, 0.0);
        let mut rb = rc.to_vec(); rb.resize(BLOCK, 0.0);
        plugin.process_stereo(&mut lb, &mut rb);
        out_l.extend_from_slice(&lb[..lc.len()]);
        out_r.extend_from_slice(&rb[..rc.len()]);
    }

    out_l.iter().zip(out_r.iter()).flat_map(|(&l, &r)| [l, r]).collect()
}
