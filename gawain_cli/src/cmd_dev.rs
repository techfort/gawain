use crate::{error::CliError, manifest::{Manifest, PluginType}};
use gawain_compiler::{parse, PluginInterpreter};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};

const BLOCK_SIZE:  usize = 2048;
const SAMPLE_RATE: u32   = 44_100;

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run(input: Option<&str>, http_port: u16, ws_port: u16) -> Result<(), CliError> {
    let manifest = load_manifest()?;

    if manifest.bundle.plugin_type == PluginType::Rust {
        return Err(CliError::Other(
            "`gawain dev` is not yet supported for Rust plugins.\n\
             Use `gawain run` for audio-only testing, or `gawain bundle` to build.".into(),
        ));
    }

    let src = fs::read_to_string(&manifest.plugin.entry)
        .map_err(|e| CliError::Other(format!("Cannot read '{}': {e}", manifest.plugin.entry)))?;
    let script = parse(&src)?;

    let dev_params: Vec<DevParam> = script.params.iter().map(DevParam::from_ast).collect();
    let interp = Arc::new(Mutex::new(PluginInterpreter::new(script, SAMPLE_RATE as f32)));

    let input_path = input.unwrap_or("dry.wav");
    let dry = load_wav(input_path)?;

    let html = DEV_HTML
        .replace("__WS_PORT__",   &ws_port.to_string())
        .replace("__HTTP_PORT__", &http_port.to_string());
    let schema_json = build_schema_json(&manifest.plugin.name, &dev_params);

    // HTTP server in its own thread — serves the dev UI to any GET request.
    let html_arc = Arc::new(html);
    { let h = Arc::clone(&html_arc);
      thread::spawn(move || serve_http(http_port, h)); }

    let ws_listener = TcpListener::bind(("127.0.0.1", ws_port))
        .map_err(|e| CliError::Other(format!("Cannot bind ws port {ws_port}: {e}")))?;

    let url = format!("http://127.0.0.1:{http_port}");
    println!("  Plugin : {}", manifest.plugin.name);
    println!("  Dev UI : {url}   (open this in your browser)");
    println!("  WS     : ws://127.0.0.1:{ws_port}");
    println!("  Input  : {input_path} ({} samples, looping)", dry.len());
    println!("  Ctrl-C to stop.\n");
    open_browser(&url);

    // Accept WS connections in a loop so the browser can reconnect on refresh.
    loop {
        let (tcp, _) = ws_listener.accept()
            .map_err(|e| CliError::Other(format!("WS accept: {e}")))?;
        tcp.set_read_timeout(Some(Duration::from_millis(5))).ok();

        let mut ws = match tungstenite::accept(tcp) {
            Ok(ws) => ws,
            Err(_)  => continue,
        };

        let _ = ws.send(Message::Text(schema_json.clone()));
        println!("  Browser connected.");
        event_loop(&mut ws, &interp, &dry, &dev_params);
        println!("  Browser disconnected — waiting for reconnect…");
    }
}

// ── Real-time event loop ──────────────────────────────────────────────────────

fn event_loop(
    ws:          &mut WebSocket<TcpStream>,
    interp:      &Arc<Mutex<PluginInterpreter>>,
    dry:         &[f32],
    dev_params:  &[DevParam],
) {
    let block_dur = Duration::from_micros(
        (BLOCK_SIZE as f64 / SAMPLE_RATE as f64 * 1_000_000.0) as u64,
    );
    let mut next_send = Instant::now();
    let mut pos = 0usize;

    loop {
        // Drain incoming messages (param changes from the browser).
        loop {
            match ws.read() {
                Ok(Message::Text(txt)) => handle_param_msg(&txt, dev_params, interp),
                Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => return,
                Err(tungstenite::Error::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => break,
                Err(_) => return,
                Ok(_) => {}
            }
        }

        // Send the next audio block when real-time schedule says so.
        if Instant::now() >= next_send {
            let mut block = looped_block(dry, pos, BLOCK_SIZE);
            pos = (pos + BLOCK_SIZE) % dry.len();

            {
                let mut locked = interp.lock().unwrap();
                locked.process_unified(&mut block);
            }

            for s in &mut block { *s = s.clamp(-1.0, 1.0); }

            let bytes: Vec<u8> = block.iter().flat_map(|s| s.to_le_bytes()).collect();
            if ws.send(Message::Binary(bytes)).is_err() { return; }

            next_send += block_dur;
            // Reset scheduler if we've fallen behind (e.g. after a slow param change).
            if next_send < Instant::now() {
                next_send = Instant::now() + block_dur;
            }
        }
    }
}

fn handle_param_msg(
    txt:        &str,
    dev_params: &[DevParam],
    interp:     &Arc<Mutex<PluginInterpreter>>,
) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(txt) else { return };
    if v["type"] != "param_change" { return }
    let Some(id)    = v["id"].as_str()              else { return };
    let Some(value) = v["value"].as_f64().map(|v| v as f32) else { return };

    let internal = dev_params.iter()
        .find(|p| p.id == id)
        .map(|p| if p.is_pct { value / 100.0 } else { value })
        .unwrap_or(value);

    interp.lock().unwrap().set_param(id, internal);
}

// ── Audio helpers ─────────────────────────────────────────────────────────────

fn looped_block(samples: &[f32], pos: usize, n: usize) -> Vec<f32> {
    let len = samples.len();
    (0..n).map(|i| samples[(pos + i) % len]).collect()
}

fn load_wav(path: &str) -> Result<Vec<f32>, CliError> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|e| CliError::Other(format!("Cannot open '{path}': {e}")))?;
    let spec  = reader.spec();
    let scale = match spec.bits_per_sample {
        8  => i8::MAX  as f32,
        16 => i16::MAX as f32,
        24 => 8_388_607.0_f32,
        _  => i32::MAX as f32,
    };
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.unwrap_or(0.0)).collect(),
        hound::SampleFormat::Int   => reader.samples::<i32>().map(|s| s.unwrap_or(0) as f32 / scale).collect(),
    };
    if spec.channels == 1 {
        Ok(samples)
    } else {
        Ok(samples.chunks(spec.channels as usize)
            .map(|ch| ch.iter().sum::<f32>() / ch.len() as f32)
            .collect())
    }
}

// ── Schema ────────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct DevParam {
    id:      String,
    label:   String,
    unit:    String,
    is_pct:  bool,
    min:     f32,
    max:     f32,
    default: f32,
}

impl DevParam {
    fn from_ast(p: &gawain_compiler::ast::ParamDef) -> Self {
        let unit   = p.unit.as_str().to_owned();
        let is_pct = unit == "%";
        Self {
            label:   p.name.replace('_', " "),
            id:      p.name.clone(),
            is_pct,
            unit,
            min:     p.min.number as f32,
            max:     p.max.number as f32,
            default: p.default.number as f32,
        }
    }
}

fn build_schema_json(plugin_name: &str, params: &[DevParam]) -> String {
    let params_json: String = params.iter().enumerate().map(|(i, p)| {
        let sep = if i > 0 { "," } else { "" };
        format!(
            r#"{sep}{{"id":"{id}","label":"{label}","unit":"{unit}","min":{min},"max":{max},"default":{default},"value":{default}}}"#,
            id = p.id, label = p.label, unit = p.unit,
            min = p.min, max = p.max, default = p.default,
        )
    }).collect();
    format!(r#"{{"type":"schema","plugin":"{plugin_name}","params":[{params_json}]}}"#)
}

// ── HTTP server ───────────────────────────────────────────────────────────────

fn serve_http(port: u16, html: Arc<String>) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) else { return };
    for stream in listener.incoming().flatten() {
        let h = Arc::clone(&html);
        thread::spawn(move || {
            let mut s = stream;
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf);
            let body = h.as_str();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(), body
            );
        });
    }
}

fn open_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/c", "start", url]).spawn();
}

fn load_manifest() -> Result<Manifest, CliError> {
    let path = Path::new("gawain.toml");
    if !path.exists() { return Err(CliError::ManifestNotFound); }
    Ok(toml::from_str(&fs::read_to_string(path)?)?)
}

// ── Embedded dev UI ───────────────────────────────────────────────────────────

const DEV_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Gawain Dev</title>
<style>
*{box-sizing:border-box;margin:0;padding:0}
body{background:#0d0d14;color:#e0e0e8;font-family:system-ui,-apple-system,sans-serif;font-size:13px;min-height:100vh;display:flex;flex-direction:column}
header{display:flex;align-items:center;gap:12px;padding:14px 20px;background:#12121e;border-bottom:1px solid #1e1e32;flex-shrink:0}
h1{font-size:15px;font-weight:600;color:#4ecdc4;flex:1}
.badge{font-size:11px;padding:2px 9px;border-radius:999px;background:#1e1e32;color:rgba(224,224,232,.5);transition:all .2s}
.badge.ok{background:rgba(78,205,196,.15);color:#4ecdc4}
.badge.err{background:rgba(255,107,107,.15);color:#ff6b6b}
.badge.playing{background:rgba(245,166,35,.15);color:#f5a623}
main{flex:1;padding:24px 20px;overflow-y:auto}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:16px}
.card{background:#12121e;border:1px solid #1e1e32;border-radius:8px;padding:16px;transition:border-color .15s}
.card:focus-within{border-color:#4ecdc4}
.card-header{display:flex;justify-content:space-between;align-items:baseline;margin-bottom:12px}
.param-label{font-size:11px;text-transform:uppercase;letter-spacing:.07em;color:rgba(224,224,232,.5)}
.param-value{font-size:13px;font-variant-numeric:tabular-nums;color:#4ecdc4;font-weight:500;min-width:60px;text-align:right}
input[type=range]{width:100%;cursor:pointer;-webkit-appearance:none;appearance:none;height:4px;background:transparent}
input[type=range]::-webkit-slider-runnable-track{height:4px;background:#1e1e32;border-radius:2px}
input[type=range]::-webkit-slider-thumb{-webkit-appearance:none;appearance:none;width:14px;height:14px;border-radius:50%;background:#4ecdc4;margin-top:-5px;box-shadow:0 0 0 2px rgba(78,205,196,.2)}
input[type=range]::-moz-range-track{height:4px;background:#1e1e32;border-radius:2px}
input[type=range]::-moz-range-thumb{width:14px;height:14px;border:none;border-radius:50%;background:#4ecdc4;box-shadow:0 0 0 2px rgba(78,205,196,.2)}
.range-labels{display:flex;justify-content:space-between;margin-top:5px;font-size:10px;color:rgba(224,224,232,.3)}
.empty{color:rgba(224,224,232,.3);text-align:center;padding:60px 0;font-size:14px}
footer{padding:10px 20px;background:#12121e;border-top:1px solid #1e1e32;font-size:11px;color:rgba(224,224,232,.3);display:flex;flex-wrap:wrap;gap:16px;flex-shrink:0}
footer code{color:rgba(78,205,196,.6)}
a{color:rgba(78,205,196,.6);text-decoration:none}
a:hover{color:#4ecdc4}
</style>
</head>
<body>
<header>
  <h1 id="title">Gawain Dev</h1>
  <span class="badge" id="ws-badge">Connecting…</span>
  <span class="badge playing" id="audio-badge" style="display:none">&#9654; Playing</span>
</header>
<main>
  <div id="grid" class="grid"><p class="empty">Waiting for plugin…</p></div>
</main>
<footer>
  <span>WS: <code>ws://localhost:__WS_PORT__</code></span>
  <span>Serve your own UI at <code>http://localhost:__HTTP_PORT__</code> or point any page at the WS above</span>
  <span><a href="__WS_PROTO_LINK__" target="_blank">Protocol reference</a></span>
</footer>
<script>
const WS_URL     = 'ws://localhost:__WS_PORT__';
const SAMPLE_RATE = 44100;
const LOOKAHEAD   = 0.15; // seconds of audio buffer ahead of playback

let ws, audioCtx, nextPlayTime = 0, playing = false;

// ── WebSocket ─────────────────────────────────────────────────────────────────

function connect() {
  const badge = document.getElementById('ws-badge');
  badge.textContent = 'Connecting…'; badge.className = 'badge';
  ws = new WebSocket(WS_URL);
  ws.binaryType = 'arraybuffer';
  ws.onopen  = () => { badge.textContent = 'Connected'; badge.className = 'badge ok'; initAudio(); };
  ws.onclose = () => { badge.textContent = 'Disconnected'; badge.className = 'badge err';
                       document.getElementById('audio-badge').style.display = 'none';
                       playing = false; setTimeout(connect, 2000); };
  ws.onerror = () => { badge.textContent = 'Error'; badge.className = 'badge err'; };
  ws.onmessage = (e) => {
    if (e.data instanceof ArrayBuffer) { scheduleChunk(new Float32Array(e.data)); }
    else { const m = JSON.parse(e.data); if (m.type === 'schema') buildUI(m); }
  };
}

// ── Audio (Web Audio API) ─────────────────────────────────────────────────────

function initAudio() {
  if (audioCtx) return;
  audioCtx = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: SAMPLE_RATE });
}

function scheduleChunk(samples) {
  if (!audioCtx) return;
  if (audioCtx.state === 'suspended') audioCtx.resume();
  const buf = audioCtx.createBuffer(1, samples.length, SAMPLE_RATE);
  buf.copyToChannel(samples, 0);
  const src = audioCtx.createBufferSource();
  src.buffer = buf;
  src.connect(audioCtx.destination);
  const now = audioCtx.currentTime;
  if (nextPlayTime < now + 0.01) nextPlayTime = now + LOOKAHEAD;
  src.start(nextPlayTime);
  nextPlayTime += buf.duration;
  if (!playing) {
    playing = true;
    const ab = document.getElementById('audio-badge');
    ab.style.display = ''; ab.textContent = '▶ Playing';
  }
}

// ── UI builder ────────────────────────────────────────────────────────────────

function buildUI(schema) {
  document.getElementById('title').textContent = schema.plugin + ' — Dev Mode';
  document.title = schema.plugin + ' \xB7 Gawain Dev';
  const grid = document.getElementById('grid');
  grid.innerHTML = '';
  if (!schema.params || !schema.params.length) {
    grid.innerHTML = '<p class="empty">No parameters.</p>'; return;
  }
  schema.params.forEach(p => grid.appendChild(makeCard(p)));
}

function makeCard(p) {
  const isHz  = p.unit === 'Hz';
  const isPct = p.unit === '%';

  const card = document.createElement('div'); card.className = 'card';
  const hdr  = document.createElement('div'); hdr.className  = 'card-header';
  const lbl  = document.createElement('span'); lbl.className = 'param-label';
  lbl.textContent = p.label || p.id;
  const val  = document.createElement('span'); val.className = 'param-value';
  val.id = 'v-' + p.id; val.textContent = fmt(p.value, p.unit);
  hdr.append(lbl, val);

  const slider = document.createElement('input');
  slider.type = 'range'; slider.min = 0; slider.max = 10000; slider.step = 1;
  slider.value = toSlider(p.value, p.min, p.max, isHz);

  slider.addEventListener('input', () => {
    const raw = fromSlider(+slider.value, p.min, p.max, isHz);
    document.getElementById('v-' + p.id).textContent = fmt(raw, p.unit);
    if (ws && ws.readyState === 1)
      ws.send(JSON.stringify({ type: 'param_change', id: p.id, value: raw }));
  });

  const rl = document.createElement('div'); rl.className = 'range-labels';
  rl.innerHTML = '<span>' + fmt(p.min, p.unit) + '</span><span>' + fmt(p.max, p.unit) + '</span>';

  card.append(hdr, slider, rl);
  return card;
}

// ── Scale helpers ─────────────────────────────────────────────────────────────

function toSlider(v, min, max, log) {
  const t = log
    ? (Math.log(Math.max(v,1e-6)) - Math.log(Math.max(min,1e-6))) /
      (Math.log(Math.max(max,1e-6)) - Math.log(Math.max(min,1e-6)))
    : (v - min) / (max - min);
  return Math.round(Math.max(0, Math.min(1, t)) * 10000);
}

function fromSlider(s, min, max, log) {
  const t = s / 10000;
  if (log) {
    const lMin = Math.log(Math.max(min,1e-6)), lMax = Math.log(Math.max(max,1e-6));
    return Math.exp(lMin + t * (lMax - lMin));
  }
  return min + t * (max - min);
}

function fmt(v, unit) {
  if (unit === '%')  return v.toFixed(1) + ' %';
  if (unit === 'ms') return Math.round(v) + ' ms';
  if (unit === 'Hz') return v >= 1000 ? (v/1000).toFixed(2) + ' kHz' : v.toFixed(1) + ' Hz';
  if (unit === 'dB') return v.toFixed(1) + ' dB';
  if (unit === 's')  return v.toFixed(3) + ' s';
  return parseFloat(v.toFixed(4)) + (unit && unit !== 'none' ? ' ' + unit : '');
}

connect();
</script>
</body>
</html>"#;
