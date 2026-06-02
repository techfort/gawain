use crate::{error::CliError, manifest::{Manifest, PluginType}};
use gawain_compiler::{
    gui_ast::{ColorScheme, Curve, Direction, GuiDef, LayoutNode},
    parse, PluginInterpreter,
};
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
    let gui = script.gui.clone();
    let interp = Arc::new(Mutex::new(PluginInterpreter::new(script, SAMPLE_RATE as f32)));

    let input_path = input.unwrap_or("dry.wav");
    let dry = load_wav(input_path)?;

    let html = DEV_HTML
        .replace("__WS_PORT__",   &ws_port.to_string())
        .replace("__HTTP_PORT__", &http_port.to_string());
    let schema_json = build_schema_json(&manifest.plugin.name, &dev_params, gui.as_ref());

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
    ws:         &mut WebSocket<TcpStream>,
    interp:     &Arc<Mutex<PluginInterpreter>>,
    dry:        &[f32],
    dev_params: &[DevParam],
) {
    let block_dur = Duration::from_micros(
        (BLOCK_SIZE as f64 / SAMPLE_RATE as f64 * 1_000_000.0) as u64,
    );
    let mut next_send = Instant::now();
    let mut pos = 0usize;

    loop {
        loop {
            match ws.read() {
                Ok(Message::Text(txt)) => handle_param_msg(&txt, dev_params, interp),
                Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => return,
                Err(tungstenite::Error::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => break,
                Err(_) => return,
                Ok(_)  => {}
            }
        }

        if Instant::now() >= next_send {
            let mut block = looped_block(dry, pos, BLOCK_SIZE);
            pos = (pos + BLOCK_SIZE) % dry.len();

            { interp.lock().unwrap().process_unified(&mut block); }
            for s in &mut block { *s = s.clamp(-1.0, 1.0); }

            let bytes: Vec<u8> = block.iter().flat_map(|s| s.to_le_bytes()).collect();
            if ws.send(Message::Binary(bytes)).is_err() { return; }

            next_send += block_dur;
            if next_send < Instant::now() { next_send = Instant::now() + block_dur; }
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
    let Some(id)    = v["id"].as_str()                   else { return };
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
    if spec.channels == 1 { Ok(samples) }
    else {
        Ok(samples.chunks(spec.channels as usize)
            .map(|ch| ch.iter().sum::<f32>() / ch.len() as f32)
            .collect())
    }
}

// ── Schema serialisation ──────────────────────────────────────────────────────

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
            label: p.name.replace('_', " "),
            id: p.name.clone(), is_pct, unit,
            min: p.min.number as f32,
            max: p.max.number as f32,
            default: p.default.number as f32,
        }
    }
}

fn build_schema_json(plugin_name: &str, params: &[DevParam], gui: Option<&GuiDef>) -> String {
    let params_json: String = params.iter().enumerate().map(|(i, p)| {
        let sep = if i > 0 { "," } else { "" };
        format!(
            r#"{sep}{{"id":"{id}","label":"{label}","unit":"{unit}","min":{min},"max":{max},"default":{default},"value":{default}}}"#,
            id = p.id, label = p.label, unit = p.unit,
            min = p.min, max = p.max, default = p.default,
        )
    }).collect();

    let layout_field = gui
        .map(|g| format!(
            r#","size":[{},{}],"layout":{}"#,
            g.size.0, g.size.1,
            serialize_layout(&g.layout)
        ))
        .unwrap_or_default();

    format!(r#"{{"type":"schema","plugin":"{plugin_name}","params":[{params_json}]{layout_field}}}"#)
}

fn serialize_layout(node: &LayoutNode) -> String {
    match node {
        LayoutNode::Split { direction, children } => {
            let dir = if *direction == Direction::Horizontal { "h" } else { "v" };
            format!(r#"{{"kind":"split","dir":"{dir}","children":[{}]}}"#, ser_children(children))
        }
        LayoutNode::Panel { title, props, children } => {
            let title = esc(title.as_deref().unwrap_or(""));
            let width = props.width.map(|w| format!(r#","width":{w}"#)).unwrap_or_default();
            format!(r#"{{"kind":"panel","title":"{title}"{width},"children":[{}]}}"#, ser_children(children))
        }
        LayoutNode::Section { title, children, .. } => {
            format!(r#"{{"kind":"section","title":"{}","children":[{}]}}"#, esc(title), ser_children(children))
        }
        LayoutNode::Row   { children } => format!(r#"{{"kind":"row","children":[{}]}}"#,   ser_children(children)),
        LayoutNode::Stack { children } => format!(r#"{{"kind":"stack","children":[{}]}}"#, ser_children(children)),
        LayoutNode::Grid  { cols, rows, children } =>
            format!(r#"{{"kind":"grid","cols":{cols},"rows":{rows},"children":[{}]}}"#, ser_children(children)),

        LayoutNode::Knob(k) => {
            let label = opt_str("label", k.label.as_deref());
            let color = opt_str("color", k.color.as_deref());
            format!(r#"{{"kind":"knob","param":"{}"{label}{color},"curve":"{}"}}"#,
                k.param, ser_curve(&k.curve))
        }
        LayoutNode::Slider(s) => {
            let label = opt_str("label", s.label.as_deref());
            let color = opt_str("color", s.color.as_deref());
            format!(r#"{{"kind":"slider","param":"{}"{label}{color},"curve":"{}"}}"#,
                s.param, ser_curve(&s.curve))
        }
        LayoutNode::Toggle(t) => {
            let label = opt_str("label", t.label.as_deref());
            format!(r#"{{"kind":"toggle","param":"{}"{label}}}"#, t.param)
        }
        LayoutNode::XYPad(xy) =>
            format!(r#"{{"kind":"xy_pad","param_x":"{}","param_y":"{}"}}"#, xy.param_x, xy.param_y),

        LayoutNode::SpectrumAnalyser(sa) =>
            format!(r#"{{"kind":"spectrum_analyser","fft_size":{fft},"min_db":{min},"max_db":{max},"smoothing":{sm},"color_scheme":"{cs}"{h}}}"#,
                fft = sa.fft_size, min = sa.min_db, max = sa.max_db, sm = sa.smoothing,
                cs  = ser_colorscheme(&sa.color_scheme),
                h   = sa.height.map(|h| format!(r#","height":{h}"#)).unwrap_or_default()),

        LayoutNode::LevelMeter(lm) =>
            format!(r#"{{"kind":"level_meter","channels":{ch},"peak_hold":{ph}{h}}}"#,
                ch = lm.channels, ph = lm.peak_hold,
                h  = lm.height.map(|h| format!(r#","height":{h}"#)).unwrap_or_default()),

        LayoutNode::Waveform(w) =>
            format!(r#"{{"kind":"waveform","duration":{}}}"#, w.duration),

        _ => r#"{"kind":"skip"}"#.to_owned(),
    }
}

fn ser_children(children: &[LayoutNode]) -> String {
    children.iter().enumerate()
        .map(|(i, c)| if i > 0 { format!(",{}", serialize_layout(c)) } else { serialize_layout(c) })
        .collect()
}

fn opt_str(key: &str, val: Option<&str>) -> String {
    val.map(|v| format!(r#","{key}":"{}""#, esc(v))).unwrap_or_default()
}

fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }

fn ser_curve(c: &Curve) -> &'static str {
    match c { Curve::Linear => "linear", Curve::Logarithmic => "log",
              Curve::Exponential(_) => "exp", Curve::SquareRoot => "sqrt" }
}

fn ser_colorscheme(cs: &ColorScheme) -> &'static str {
    match cs { ColorScheme::Fire => "fire", ColorScheme::Ice => "ice",
               ColorScheme::Neon => "neon", _ => "default" }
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
            let _ = write!(s,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(), body);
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
body{background:#0d0d14;color:#e0e0e8;font-family:system-ui,-apple-system,sans-serif;font-size:13px;height:100vh;display:flex;flex-direction:column;overflow:hidden}
header{display:flex;align-items:center;gap:10px;padding:11px 18px;background:#12121e;border-bottom:1px solid #1e1e32;flex-shrink:0}
h1{font-size:14px;font-weight:600;color:#4ecdc4;flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.badge{font-size:11px;padding:2px 8px;border-radius:999px;background:#1e1e32;color:rgba(224,224,232,.45);white-space:nowrap;transition:background .2s,color .2s}
.badge.ok{background:rgba(78,205,196,.15);color:#4ecdc4}
.badge.err{background:rgba(255,107,107,.15);color:#ff6b6b}
.badge.playing{background:rgba(245,166,35,.15);color:#f5a623}
#root{flex:1;display:flex;overflow:hidden}
/* ── layout primitives ── */
.split-h{display:flex;flex-direction:row;flex:1;overflow:hidden}
.split-v{display:flex;flex-direction:column;flex:1;overflow:hidden}
.layout-panel{display:flex;flex-direction:column;overflow:hidden;border-right:1px solid #1e1e32}
.layout-panel:last-child{border-right:none;flex:1}
.panel-title{font-size:10px;text-transform:uppercase;letter-spacing:.08em;color:rgba(224,224,232,.4);padding:10px 14px 6px;flex-shrink:0}
.panel-body{flex:1;padding:12px 14px;overflow-y:auto;display:flex;flex-direction:column;gap:10px}
.layout-section{display:flex;flex-direction:column;gap:8px}
.section-title{font-size:10px;text-transform:uppercase;letter-spacing:.07em;color:rgba(224,224,232,.3);padding:4px 0;border-bottom:1px solid #1e1e32;margin-bottom:2px}
.row{display:flex;flex-direction:row;gap:8px;flex-wrap:wrap}
/* ── param card ── */
.card{background:#0a0a12;border:1px solid #1a1a2e;border-radius:7px;padding:12px;transition:border-color .15s}
.card:focus-within{border-color:var(--card-color,#4ecdc4)}
.card-hdr{display:flex;justify-content:space-between;align-items:baseline;margin-bottom:9px}
.param-label{font-size:10px;text-transform:uppercase;letter-spacing:.07em;color:rgba(224,224,232,.45)}
.param-value{font-size:12px;font-variant-numeric:tabular-nums;color:var(--card-color,#4ecdc4);font-weight:500}
input[type=range]{width:100%;cursor:pointer;-webkit-appearance:none;appearance:none;height:3px;background:transparent;outline:none}
input[type=range]::-webkit-slider-runnable-track{height:3px;background:#1e1e32;border-radius:2px}
input[type=range]::-webkit-slider-thumb{-webkit-appearance:none;width:13px;height:13px;border-radius:50%;background:var(--card-color,#4ecdc4);margin-top:-5px;box-shadow:0 0 0 3px rgba(0,0,0,.4)}
input[type=range]::-moz-range-track{height:3px;background:#1e1e32;border-radius:2px}
input[type=range]::-moz-range-thumb{width:13px;height:13px;border:none;border-radius:50%;background:var(--card-color,#4ecdc4)}
.range-labels{display:flex;justify-content:space-between;margin-top:4px;font-size:10px;color:rgba(224,224,232,.25)}
/* ── viz ── */
canvas{display:block;width:100%;border-radius:5px;background:#080810}
.flat-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(190px,1fr));gap:14px;padding:18px;overflow-y:auto;flex:1}
footer{padding:8px 18px;background:#12121e;border-top:1px solid #1e1e32;font-size:10px;color:rgba(224,224,232,.25);display:flex;gap:16px;flex-shrink:0}
footer code{color:rgba(78,205,196,.5)}
.hint{font-size:11px;padding:6px 10px;background:rgba(245,166,35,.1);color:#f5a623;border-radius:5px;text-align:center;cursor:pointer}
</style>
</head>
<body>
<header>
  <h1 id="title">Gawain Dev</h1>
  <span class="badge" id="ws-badge">Connecting…</span>
  <span class="badge playing" id="audio-badge" style="display:none">&#9654; Playing</span>
</header>
<div id="root"><div class="flat-grid" id="flat-grid"><p style="color:rgba(224,224,232,.3);text-align:center;padding:40px 0">Waiting for plugin…</p></div></div>
<footer>
  <span>WS <code>ws://localhost:__WS_PORT__</code></span>
  <span>HTTP <code>http://localhost:__HTTP_PORT__</code></span>
  <span>Replace this page with your own UI — same WS protocol</span>
</footer>
<script>
const WS_URL = 'ws://localhost:__WS_PORT__';
const SR     = 44100;
const AHEAD  = 0.15;

let ws, audioCtx, masterGain, analyser, nextPt = 0, playing = false;
let schema = null, vizList = [], peakL = 0, peakR = 0, peakTL = 0, peakTR = 0;

// ── WebSocket ─────────────────────────────────────────────────────────────────
function connect() {
  const b = document.getElementById('ws-badge');
  b.textContent = 'Connecting…'; b.className = 'badge';
  ws = new WebSocket(WS_URL);
  ws.binaryType = 'arraybuffer';
  ws.onopen  = () => { b.textContent = 'Connected'; b.className = 'badge ok'; initAudio(); };
  ws.onclose = () => { b.textContent = 'Disconnected'; b.className = 'badge err';
                       document.getElementById('audio-badge').style.display = 'none';
                       playing = false; setTimeout(connect, 2000); };
  ws.onerror = () => { b.textContent = 'Error'; b.className = 'badge err'; };
  ws.onmessage = e => {
    if (e.data instanceof ArrayBuffer) scheduleChunk(new Float32Array(e.data));
    else { const m = JSON.parse(e.data); if (m.type === 'schema') buildUI(m); }
  };
}

// ── Audio ─────────────────────────────────────────────────────────────────────
function initAudio() {
  if (audioCtx) return;
  audioCtx = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: SR });
  masterGain = audioCtx.createGain();
  analyser = audioCtx.createAnalyser();
  analyser.fftSize = 2048;
  analyser.smoothingTimeConstant = 0.75;
  masterGain.connect(analyser);
  analyser.connect(audioCtx.destination);
  // Apply analyser settings from schema if it arrived before audio init
  if (schema) applyAnalyserSettings(schema);
}

function scheduleChunk(samples) {
  if (!audioCtx) return;
  if (audioCtx.state === 'suspended') audioCtx.resume();
  const buf = audioCtx.createBuffer(1, samples.length, SR);
  buf.copyToChannel(samples, 0);
  const src = audioCtx.createBufferSource();
  src.buffer = buf;
  src.connect(masterGain);
  const now = audioCtx.currentTime;
  if (nextPt < now + 0.01) nextPt = now + AHEAD;
  src.start(nextPt);
  nextPt += buf.duration;
  if (!playing) {
    playing = true;
    const ab = document.getElementById('audio-badge');
    ab.style.display = ''; ab.textContent = '▶ Playing';
    requestAnimationFrame(drawFrame);
  }
}

function applyAnalyserSettings(s) {
  if (!analyser) return;
  const sa = findFirst(s.layout, 'spectrum_analyser');
  if (sa) { analyser.fftSize = sa.fft_size || 2048; analyser.smoothingTimeConstant = sa.smoothing || 0.75; }
}

// Click anywhere to unlock AudioContext on first interaction
document.body.addEventListener('click', () => {
  if (audioCtx && audioCtx.state === 'suspended') audioCtx.resume();
});

// ── UI builder ────────────────────────────────────────────────────────────────
function buildUI(s) {
  schema = s;
  document.getElementById('title').textContent = s.plugin + ' — Dev Mode';
  document.title = s.plugin + ' \xB7 Gawain Dev';
  vizList = [];

  if (s.layout) {
    applyAnalyserSettings(s);
    const root = document.getElementById('root');
    root.innerHTML = '';
    renderNode(s.layout, root, s.params);
  } else {
    // No gui block — fall back to flat grid
    const grid = document.getElementById('flat-grid');
    grid.innerHTML = '';
    s.params.forEach(p => grid.appendChild(makeCard(p, null)));
  }
}

function renderNode(node, container, params) {
  if (!node || node.kind === 'skip') return;
  switch (node.kind) {
    case 'split': {
      const el = mk('div', node.dir === 'h' ? 'split-h' : 'split-v');
      node.children.forEach(c => renderNode(c, el, params));
      container.appendChild(el);
      break;
    }
    case 'panel': {
      const el = mk('div', 'layout-panel');
      if (node.width) { el.style.flex = '0 0 ' + node.width + 'px'; el.style.minWidth = node.width + 'px'; }
      if (node.title) { const t = mk('div','panel-title'); t.textContent = node.title; el.appendChild(t); }
      const body = mk('div', 'panel-body');
      node.children.forEach(c => renderNode(c, body, params));
      el.appendChild(body);
      container.appendChild(el);
      break;
    }
    case 'section': {
      const el = mk('div', 'layout-section');
      const t = mk('div','section-title'); t.textContent = node.title; el.appendChild(t);
      node.children.forEach(c => renderNode(c, el, params));
      container.appendChild(el);
      break;
    }
    case 'row': {
      const el = mk('div','row');
      node.children.forEach(c => renderNode(c, el, params));
      container.appendChild(el);
      break;
    }
    case 'stack': {
      const el = mk('div');
      el.style.cssText = 'display:flex;flex-direction:column;gap:8px;';
      node.children.forEach(c => renderNode(c, el, params));
      container.appendChild(el);
      break;
    }
    case 'knob':
    case 'slider':
    case 'toggle': {
      const p = params.find(p => p.id === node.param);
      if (p) container.appendChild(makeCard(p, node));
      break;
    }
    case 'xy_pad': {
      const px = params.find(p => p.id === node.param_x);
      const py = params.find(p => p.id === node.param_y);
      if (px) container.appendChild(makeCard(px, null));
      if (py) container.appendChild(makeCard(py, null));
      break;
    }
    case 'spectrum_analyser': {
      const h = node.height || 140;
      const canvas = document.createElement('canvas');
      canvas.height = h; canvas.width = 512;
      canvas.style.height = h + 'px';
      container.appendChild(canvas);
      vizList.push({ canvas, def: node, type: 'spectrum_analyser' });
      break;
    }
    case 'level_meter': {
      const h = node.height || 80;
      const canvas = document.createElement('canvas');
      canvas.height = h; canvas.width = 128;
      canvas.style.height = h + 'px';
      container.appendChild(canvas);
      vizList.push({ canvas, def: node, type: 'level_meter' });
      break;
    }
    case 'waveform': {
      const h = node.height || 80;
      const canvas = document.createElement('canvas');
      canvas.height = h; canvas.width = 512;
      canvas.style.height = h + 'px';
      container.appendChild(canvas);
      vizList.push({ canvas, def: node, type: 'waveform' });
      break;
    }
  }
}

function makeCard(p, def) {
  const color = def?.color || '#4ecdc4';
  const isLog = def?.curve === 'log' || (p.unit === 'Hz' && p.max > 1000);
  const card = mk('div', 'card');
  card.style.setProperty('--card-color', color);
  const hdr = mk('div','card-hdr');
  const lbl = mk('span','param-label'); lbl.textContent = def?.label || p.label || p.id;
  const val = mk('span','param-value'); val.id = 'v-' + p.id; val.textContent = fmt(p.value, p.unit);
  hdr.append(lbl, val);
  const slider = document.createElement('input');
  slider.type = 'range'; slider.min = 0; slider.max = 10000; slider.step = 1;
  slider.value = toSlider(p.value, p.min, p.max, isLog);
  slider.addEventListener('input', () => {
    const raw = fromSlider(+slider.value, p.min, p.max, isLog);
    document.getElementById('v-' + p.id).textContent = fmt(raw, p.unit);
    if (ws && ws.readyState === 1) ws.send(JSON.stringify({ type:'param_change', id:p.id, value:raw }));
  });
  const rl = mk('div','range-labels');
  rl.innerHTML = '<span>' + fmt(p.min, p.unit) + '</span><span>' + fmt(p.max, p.unit) + '</span>';
  card.append(hdr, slider, rl);
  return card;
}

// ── Visualisation ─────────────────────────────────────────────────────────────
function drawFrame() {
  if (!analyser) { requestAnimationFrame(drawFrame); return; }
  vizList.forEach(v => {
    // Sync canvas pixel width to display width
    const w = v.canvas.parentElement ? v.canvas.parentElement.clientWidth : 512;
    if (w > 0 && v.canvas.width !== w) v.canvas.width = w;
    if (v.type === 'spectrum_analyser') drawSpectrum(v.canvas, v.def);
    else if (v.type === 'level_meter')  drawLevel(v.canvas, v.def);
    else if (v.type === 'waveform')     drawWaveform(v.canvas, v.def);
  });
  requestAnimationFrame(drawFrame);
}

function drawSpectrum(canvas, def) {
  const ctx = canvas.getContext('2d');
  const W = canvas.width, H = canvas.height;
  const bins = analyser.frequencyBinCount;
  const data = new Float32Array(bins);
  analyser.getFloatFrequencyData(data);
  ctx.fillStyle = '#06060e'; ctx.fillRect(0, 0, W, H);
  const bw = W / bins;
  const minDb = def.min_db || -80, maxDb = def.max_db || 0;
  for (let i = 0; i < bins; i++) {
    const t = Math.max(0, Math.min(1, (data[i] - minDb) / (maxDb - minDb)));
    if (t < 0.005) continue;
    const bh = t * H;
    ctx.fillStyle = specColor(def.color_scheme, t);
    ctx.fillRect(i * bw, H - bh, Math.max(1, bw - 0.5), bh);
  }
}

function drawLevel(canvas, def) {
  const ctx = canvas.getContext('2d');
  const W = canvas.width, H = canvas.height;
  const data = new Float32Array(analyser.fftSize);
  analyser.getFloatTimeDomainData(data);
  const rms = Math.sqrt(data.reduce((s,v) => s+v*v, 0) / data.length);
  const t   = Math.max(0, Math.min(1, (20*Math.log10(Math.max(rms,1e-5)) + 60) / 60));
  ctx.fillStyle = '#06060e'; ctx.fillRect(0, 0, W, H);
  const ch = def.channels >= 2 ? 2 : 1;
  const barW = Math.floor((W - (ch+1)*4) / ch);
  const grad = ctx.createLinearGradient(0, H, 0, 0);
  grad.addColorStop(0,   '#1a9e4a');
  grad.addColorStop(0.6, '#a8d400');
  grad.addColorStop(0.85,'#f5a623');
  grad.addColorStop(1.0, '#ff3b30');
  ctx.fillStyle = grad;
  for (let c = 0; c < ch; c++) {
    const x = 4 + c*(barW+4);
    ctx.fillRect(x, H - t*H, barW, t*H);
  }
  // Peak hold
  if (def.peak_hold) {
    const now = Date.now();
    if (t > peakL) { peakL = t; peakTL = now; }
    else if (now - peakTL > 1800) peakL = Math.max(0, peakL - 0.01);
    if (peakL > 0.01) {
      ctx.fillStyle = peakL > 0.85 ? '#ff3b30' : peakL > 0.6 ? '#f5a623' : '#1a9e4a';
      for (let c = 0; c < ch; c++) {
        const x = 4 + c*(barW+4);
        ctx.fillRect(x, H - peakL*H - 2, barW, 2);
      }
    }
  }
}

function drawWaveform(canvas, def) {
  const ctx = canvas.getContext('2d');
  const W = canvas.width, H = canvas.height;
  const data = new Float32Array(analyser.fftSize);
  analyser.getFloatTimeDomainData(data);
  ctx.fillStyle = '#06060e'; ctx.fillRect(0, 0, W, H);
  ctx.strokeStyle = '#4ecdc4'; ctx.lineWidth = 1.5;
  ctx.beginPath();
  const step = data.length / W;
  for (let x = 0; x < W; x++) {
    const v = data[Math.floor(x * step)];
    const y = (1 - (v * 0.5 + 0.5)) * H;
    x === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
  }
  ctx.stroke();
}

function specColor(scheme, t) {
  if (scheme === 'fire') {
    if (t < 0.5) return 'rgb(' + Math.round(t*2*220) + ',0,0)';
    const u = (t-0.5)*2;
    return 'rgb(220,' + Math.round(u*230) + ',' + Math.round(u*u*60) + ')';
  }
  if (scheme === 'ice') return 'rgb(' + Math.round(t*80) + ',' + Math.round(140+t*115) + ',255)';
  if (scheme === 'neon') return 'rgba(78,205,196,' + (0.2+t*0.8) + ')';
  return 'rgba(78,205,196,' + (0.2+t*0.8) + ')';
}

// ── Scale helpers ─────────────────────────────────────────────────────────────
function toSlider(v,min,max,log){
  const t=log?(Math.log(Math.max(v,1e-6))-Math.log(Math.max(min,1e-6)))/(Math.log(Math.max(max,1e-6))-Math.log(Math.max(min,1e-6))):(v-min)/(max-min);
  return Math.round(Math.max(0,Math.min(1,t))*10000);
}
function fromSlider(s,min,max,log){
  const t=s/10000;
  if(log){const lMin=Math.log(Math.max(min,1e-6)),lMax=Math.log(Math.max(max,1e-6));return Math.exp(lMin+t*(lMax-lMin));}
  return min+t*(max-min);
}
function fmt(v,unit){
  if(unit==='%') return v.toFixed(1)+' %';
  if(unit==='ms') return Math.round(v)+' ms';
  if(unit==='Hz') return v>=1000?(v/1000).toFixed(2)+' kHz':v.toFixed(1)+' Hz';
  if(unit==='dB') return v.toFixed(1)+' dB';
  if(unit==='s')  return v.toFixed(3)+' s';
  return parseFloat(v.toFixed(4))+(unit&&unit!=='none'?' '+unit:'');
}

// ── Utils ─────────────────────────────────────────────────────────────────────
function mk(tag,cls){const e=document.createElement(tag);if(cls)e.className=cls;return e;}
function findFirst(node,kind){
  if(!node)return null;
  if(node.kind===kind)return node;
  if(node.children)for(const c of node.children){const r=findFirst(c,kind);if(r)return r;}
  return null;
}

connect();
</script>
</body>
</html>"#;
