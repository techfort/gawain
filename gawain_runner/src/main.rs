/// gawain_runner — process a WAV file through any Gawain-Script plugin.
///
/// # Usage
///
///   gawain_runner [OPTIONS] --plugin <file.gawain> --input <in.wav> --output <out.wav>
///
/// # Options
///
///   --plugin  <path>        Path to a .gawain plugin file (required)
///   --input   <path>        Input WAV file (required unless --list-params)
///   --output  <path>        Output WAV file (default: out.wav)
///   --param   name=value    Override a parameter value (repeatable)
///   --stereo                Force stereo processing path
///   --block   <N>           Block size in samples (default: 512)
///   --list-params           Print available parameters and exit
///   --info                  Print plugin metadata and exit
///
/// # Examples
///
///   # Basic: run space_echo with default parameters
///   gawain_runner --plugin space_echo.gawain --input dry.wav --output wet.wav
///
///   # Override parameters
///   gawain_runner --plugin space_echo.gawain \
///                 --input dry.wav --output wet.wav \
///                 --param delay_time=400 --param feedback=0.6 --param dry_wet=0.75
///
///   # See what parameters a plugin accepts
///   gawain_runner --plugin vibe_filter.gawain --list-params
use gawain_compiler::{parse, PluginInterpreter};


fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        print_usage();
        std::process::exit(0);
    }

    let cfg = match parse_args(&args) {
        Ok(c)  => c,
        Err(e) => { eprintln!("Error: {e}"); print_usage(); std::process::exit(1); }
    };

    // ── Load and parse the plugin ─────────────────────────────────────────────

    let src = std::fs::read_to_string(&cfg.plugin_path)
        .unwrap_or_else(|e| fatal(&format!("Cannot read '{}': {e}", cfg.plugin_path)));

    let script = parse(&src)
        .unwrap_or_else(|e| fatal(&format!("Parse error in '{}': {e}", cfg.plugin_path)));

    // ── Info / list-params shortcuts ──────────────────────────────────────────

    if cfg.list_params {
        let dummy = PluginInterpreter::new(script.clone(), 44_100.0);
        println!("\n  {} — parameters\n", dummy.plugin_name());
        println!("  {:<18} {:>10}   {}", "Name", "Default", "Range");
        println!("  {}", "─".repeat(60));
        for p in dummy.param_schema() {
            let unit = p.unit.as_str();
            let default_str = format!("{}{unit}", p.default.number);
            let range_str   = format!("[{}{unit} .. {}{unit}]", p.min.number, p.max.number);
            println!("  {:<18} {:>10}   {range_str}", p.name, default_str);
        }
        println!();
        return;
    }

    if cfg.info {
        let dummy = PluginInterpreter::new(script.clone(), 44_100.0);
        println!("\n  Plugin: {}", dummy.plugin_name());
        println!("  Author: {}", dummy.plugin_author());
        println!("  Version: {}", dummy.plugin_version());
        println!("  Parameters: {}", script.params.len());
        println!("  process_unified: {}", script.process_unified.is_some());
        println!("  process_stereo:  {}", script.process_stereo.is_some());
        println!("  GUI block:       {}", script.gui.is_some());
        println!();
        return;
    }

    let input_path = cfg.input_path.as_deref()
        .unwrap_or_else(|| fatal("--input is required"));
    let output_path = cfg.output_path.as_deref().unwrap_or("out.wav");

    // ── Open input WAV ────────────────────────────────────────────────────────

    let mut reader = hound::WavReader::open(input_path)
        .unwrap_or_else(|e| fatal(&format!("Cannot open input '{}': {e}", input_path)));

    let spec = reader.spec();
    let sample_rate = spec.sample_rate as f32;
    let channels    = spec.channels as usize;

    println!("  Plugin  : {}", script.meta.name);
    println!("  Input   : {} ({} Hz, {} ch, {:?})",
             input_path, spec.sample_rate, channels, spec.sample_format);
    println!("  Output  : {}", output_path);
    println!("  Block   : {} samples", cfg.block_size);

    // ── Build interpreter ─────────────────────────────────────────────────────

    let mut plugin = PluginInterpreter::new(script, sample_rate);

    for (name, value) in &cfg.params {
        if !plugin.set_param(name, *value) {
            eprintln!("  Warning: unknown parameter '{name}' — ignored");
        } else {
            println!("  Param   : {name} = {value}");
        }
    }

    // ── Determine processing path ─────────────────────────────────────────────

    let use_stereo = cfg.stereo || channels == 2;

    // ── Read all samples ──────────────────────────────────────────────────────

    let samples_i32: Vec<i32> = match spec.sample_format {
        hound::SampleFormat::Int   => reader.samples::<i32>()
            .map(|s| s.unwrap_or(0))
            .collect(),
        hound::SampleFormat::Float => reader.samples::<f32>()
            .map(|s| (s.unwrap_or(0.0) * i32::MAX as f32) as i32)
            .collect(),
    };

    let scale = match spec.bits_per_sample {
        8  => i8::MAX  as f32,
        16 => i16::MAX as f32,
        24 => 8_388_607.0_f32,
        _  => i32::MAX as f32,
    };

    let samples_f: Vec<f32> = samples_i32.iter()
        .map(|&s| s as f32 / scale)
        .collect();

    // ── Process ───────────────────────────────────────────────────────────────

    let total_frames = samples_f.len() / channels;
    println!("  Frames  : {total_frames}");

    let out_f = if use_stereo && channels == 2 {
        process_stereo(&mut plugin, &samples_f, cfg.block_size)
    } else {
        process_mono(&mut plugin, &samples_f, channels, cfg.block_size)
    };

    // ── Write output WAV ──────────────────────────────────────────────────────

    let out_spec = hound::WavSpec {
        channels:         spec.channels,
        sample_rate:      spec.sample_rate,
        bits_per_sample:  32,
        sample_format:    hound::SampleFormat::Float,
    };

    let mut writer = hound::WavWriter::create(output_path, out_spec)
        .unwrap_or_else(|e| fatal(&format!("Cannot create output '{}': {e}", output_path)));

    for &s in &out_f {
        writer.write_sample(s).unwrap_or_else(|e| fatal(&format!("Write error: {e}")));
    }
    writer.finalize().unwrap_or_else(|e| fatal(&format!("Finalize error: {e}")));

    // ── Stats ─────────────────────────────────────────────────────────────────

    let in_peak  = samples_f.iter().cloned().map(f32::abs).fold(0.0_f32, f32::max);
    let out_peak = out_f.iter().cloned().map(f32::abs).fold(0.0_f32, f32::max);
    let out_rms  = {
        let sq: f32 = out_f.iter().map(|&s| s * s).sum();
        (sq / out_f.len() as f32).sqrt()
    };

    println!("  Done.");
    println!("  In  peak : {:.4}  ({:.1} dBFS)", in_peak,  20.0 * in_peak.max(1e-9).log10());
    println!("  Out peak : {:.4}  ({:.1} dBFS)", out_peak, 20.0 * out_peak.max(1e-9).log10());
    println!("  Out RMS  : {:.4}  ({:.1} dBFS)", out_rms,  20.0 * out_rms.max(1e-9).log10());
}

// ── Processing helpers ────────────────────────────────────────────────────────

fn process_mono(
    plugin: &mut PluginInterpreter,
    samples: &[f32],
    channels: usize,
    block_size: usize,
) -> Vec<f32> {
    // De-interleave to mono (average channels if stereo source).
    let frames: Vec<f32> = if channels == 1 {
        samples.to_vec()
    } else {
        samples.chunks(channels)
            .map(|ch| ch.iter().sum::<f32>() / channels as f32)
            .collect()
    };

    let mut out_frames = Vec::with_capacity(frames.len());
    for chunk in frames.chunks(block_size) {
        let mut buf = chunk.to_vec();
        if buf.len() < block_size {
            buf.resize(block_size, 0.0);
        }
        plugin.process_unified(&mut buf);
        out_frames.extend_from_slice(&buf[..chunk.len()]);
    }

    // Re-interleave if stereo output needed.
    if channels == 1 {
        out_frames
    } else {
        out_frames.iter().flat_map(|&s| vec![s; channels]).collect()
    }
}

fn process_stereo(
    plugin: &mut PluginInterpreter,
    samples: &[f32],
    block_size: usize,
) -> Vec<f32> {
    // De-interleave: LRLRLR → [L…] [R…]
    let n = samples.len() / 2;
    let mut left:  Vec<f32> = Vec::with_capacity(n);
    let mut right: Vec<f32> = Vec::with_capacity(n);
    for pair in samples.chunks(2) {
        left.push(pair[0]);
        right.push(*pair.get(1).unwrap_or(&pair[0]));
    }

    let mut out_l = Vec::with_capacity(n);
    let mut out_r = Vec::with_capacity(n);

    for (lc, rc) in left.chunks(block_size).zip(right.chunks(block_size)) {
        let pad = block_size;
        let mut lb = lc.to_vec(); lb.resize(pad, 0.0);
        let mut rb = rc.to_vec(); rb.resize(pad, 0.0);
        plugin.process_stereo(&mut lb, &mut rb);
        out_l.extend_from_slice(&lb[..lc.len()]);
        out_r.extend_from_slice(&rb[..rc.len()]);
    }

    // Re-interleave.
    out_l.iter().zip(out_r.iter()).flat_map(|(&l, &r)| [l, r]).collect()
}

// ── Argument parsing ──────────────────────────────────────────────────────────

struct Config {
    plugin_path:  String,
    input_path:   Option<String>,
    output_path:  Option<String>,
    params:       Vec<(String, f32)>,
    block_size:   usize,
    stereo:       bool,
    list_params:  bool,
    info:         bool,
}

fn parse_args(args: &[String]) -> Result<Config, String> {
    let mut cfg = Config {
        plugin_path: String::new(),
        input_path:  None,
        output_path: None,
        params:      Vec::new(),
        block_size:  512,
        stereo:      false,
        list_params: false,
        info:        false,
    };

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--plugin" => {
                i += 1;
                cfg.plugin_path = args.get(i).ok_or("--plugin requires a path")?.clone();
            }
            "--input" | "-i" => {
                i += 1;
                cfg.input_path = Some(args.get(i).ok_or("--input requires a path")?.clone());
            }
            "--output" | "-o" => {
                i += 1;
                cfg.output_path = Some(args.get(i).ok_or("--output requires a path")?.clone());
            }
            "--param" | "-p" => {
                i += 1;
                let kv = args.get(i).ok_or("--param requires name=value")?;
                let mut parts = kv.splitn(2, '=');
                let name  = parts.next().ok_or("--param: missing name")?.trim().to_owned();
                let value: f32 = parts.next()
                    .ok_or("--param: missing value (use name=value)")?
                    .trim().parse()
                    .map_err(|_| format!("--param: '{}' is not a valid float", kv))?;
                cfg.params.push((name, value));
            }
            "--block" => {
                i += 1;
                cfg.block_size = args.get(i).ok_or("--block requires a number")?
                    .parse().map_err(|_| "--block must be an integer")?;
            }
            "--stereo"      => cfg.stereo      = true,
            "--list-params" => cfg.list_params = true,
            "--info"        => cfg.info        = true,
            other => return Err(format!("Unknown argument: {other}")),
        }
        i += 1;
    }

    if cfg.plugin_path.is_empty() {
        return Err("--plugin is required".into());
    }

    Ok(cfg)
}

fn print_usage() {
    println!(r#"
gawain_runner — process a WAV file through a Gawain-Script plugin

Usage:
  gawain_runner --plugin <file.gawain> --input <in.wav> [OPTIONS]

Options:
  --plugin  <path>        Gawain-Script plugin file (required)
  --input   <path>        Input WAV file
  --output  <path>        Output WAV file (default: out.wav)
  --param   name=value    Override a parameter (repeatable)
  --stereo                Force stereo processing path
  --block   <N>           Block size in samples (default: 512)
  --list-params           List plugin parameters and exit
  --info                  Show plugin metadata and exit

Examples:
  # Inspect a plugin
  gawain_runner --plugin space_echo.gawain --list-params

  # Process with defaults
  gawain_runner --plugin space_echo.gawain --input dry.wav --output wet.wav

  # Override parameters
  gawain_runner --plugin space_echo.gawain \
    --input dry.wav --output wet.wav \
    --param delay_time=400 --param feedback=0.6
"#);
}

fn fatal(msg: &str) -> ! {
    eprintln!("gawain_runner: {msg}");
    std::process::exit(1);
}
