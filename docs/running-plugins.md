# Running Plugins

Gawain plugins run in three environments.  
The DSP core is identical in all three — only the host wrapper changes.

---

## Overview

```
┌─────────────────────────────────────────────────────────────────────┐
│                      gawain_core  (same in all modes)               │
│          SignalStream · BiquadFilter · DelayLine · SPSC             │
└──────────────┬──────────────────┬───────────────────┬──────────────┘
               │                  │                   │
       ┌───────▼──────┐   ┌───────▼──────┐   ┌───────▼──────┐
       │ CLAP / VST3  │   │  Greenknight │   │   JackDAW    │
       │  DAW plugin  │   │   Headless   │   │   Browser    │
       │  (native)    │   │   server     │   │   + WASM     │
       └──────────────┘   └──────────────┘   └──────────────┘
```

---

## Mode 1 — DAW plugin (CLAP / VST3)

### What this mode does

The plugin appears in your DAW's plugin list. The DAW calls `process()` on every audio block at the host sample rate. The GUI is hosted in an embedded WebView.

### Directory layout

```
my-plugin/
├── Cargo.toml
├── plugin.gawain
├── build.rs                ← runs gawain_compiler
└── src/
    ├── lib.rs              ← CLAP / VST3 entry points
    ├── plugin_gen.rs       ← generated (do not edit)
    └── gui_server.rs       ← WebSocket bridge, opens WebView
```

### `build.rs`

```rust
fn main() {
    use gawain_compiler::{parse, generate, CodegenConfig};

    let src  = std::fs::read_to_string("plugin.gawain").unwrap();
    let ast  = parse(&src).expect("Gawain-Script parse error");
    let code = generate(&ast, &CodegenConfig {
        block_size:        128,
        max_delay_samples: 192_000,   // 2 s @ 96 kHz
        serde:             true,
    }).expect("codegen error");

    std::fs::write("src/plugin_gen.rs", code).unwrap();
    println!("cargo:rerun-if-changed=plugin.gawain");
}
```

### `src/lib.rs` sketch

```rust
mod plugin_gen;   // generated struct SpaceEcho + impl AudioProcessor<128>
use plugin_gen::*;

use gawain_core::{AudioProcessor, ProcessContext, SignalStream};
use gawain_gui::{GuiBridge, AudioThreadHandle};

struct PluginHost {
    // Audio thread — holds the DSP processor and parameter receiver.
    processor:     SpaceEcho,
    audio_handle:  AudioThreadHandle,
    ctx:           ProcessContext,
    waveform_head: usize,
}

impl PluginHost {
    fn new(sample_rate: f32) -> Self {
        let schema       = build_schema();           // from GuiSchema builder
        let (bridge, ah) = GuiBridge::from_schema(schema);

        Self {
            processor:     SpaceEcho::with_defaults(sample_rate),
            audio_handle:  ah,
            ctx:           ProcessContext::new(sample_rate, 128),
            waveform_head: 0,
        }
    }

    // Called by the DAW on the audio thread — zero allocation.
    fn process(&mut self, buffer: &mut [f32]) {
        // 1. Drain GUI parameter changes.
        self.audio_handle.flush_params(|slot, value| {
            match slot {
                0 => self.processor.params_mut().delay_time = value,
                1 => self.processor.params_mut().feedback   = value,
                2 => self.processor.params_mut().hi_cut     = value,
                _ => {}
            }
        });

        // 2. Process audio.
        let mut stream: SignalStream<128> = SignalStream::silence();
        stream.as_mut_slice().copy_from_slice(&buffer[..128]);
        self.processor.process(&self.ctx, &mut stream);
        buffer[..128].copy_from_slice(stream.as_slice());

        // 3. Push analysis data for the GUI.
        let fft = compute_fft(stream.as_slice());   // your FFT impl
        self.audio_handle.push_analysis(
            &fft, stream.as_slice(), &mut self.waveform_head,
            stream.rms(), stream.rms(), stream.peak(), stream.peak(),
        );
    }
}
```

### GUI host (WebView)

```rust
// In the control thread, after the plugin initialises:
use gawain_gui::GuiBridge;

let (bridge, audio_handle) = GuiBridge::from_schema(schema);

// Serve the React app from the gawain_ui/dist/ folder via wry.
// Open a WebSocket on ws://127.0.0.1:9001 and forward messages.

std::thread::spawn(move || {
    let listener = std::net::TcpListener::bind("127.0.0.1:9001").unwrap();
    for stream in listener.incoming() {
        let mut ws = tungstenite::accept(stream.unwrap()).unwrap();
        // Send the schema on connect.
        ws.send(tungstenite::Message::Text(bridge.handshake_json())).unwrap();
        // Forward incoming messages to the DSP.
        for msg in ws.iter() {
            if let Ok(tungstenite::Message::Text(json)) = msg {
                if let Some(reply) = bridge.on_gui_message(&json) {
                    ws.send(tungstenite::Message::Text(reply)).unwrap();
                }
            }
        }
    }
});
```

---

## Mode 2 — Headless / Greenknight

Greenknight runs the DSP core without a GUI, inside a server pipeline.  
Use cases: automated mastering, batch rendering, ML-driven parameter control, A/B testing, CI audio regression tests.

### Running headless

```rust
use gawain_compiler::{parse, generate, CodegenConfig};
use gawain_core::{AudioProcessor, ProcessContext, SignalStream};

fn main() {
    // Load and compile the plugin.
    let src    = std::fs::read_to_string("plugins/space_echo.gawain").unwrap();
    let ast    = parse(&src).unwrap();
    let code   = generate(&ast, &CodegenConfig::default()).unwrap();

    // In a real build pipeline, `code` is compiled via build.rs.
    // Here we assume the struct is already compiled in.
    // (See build.rs example above.)
}
```

### Rehydrating state from JSON

Because every parameter implements `serde`, you can snapshot and restore full plugin state:

```rust
// Save state.
let state_json = serde_json::to_string(plugin.params()).unwrap();
std::fs::write("session.json", &state_json).unwrap();

// Restore state on next launch.
let params: SpaceEchoParams = serde_json::from_str(
    &std::fs::read_to_string("session.json").unwrap()
).unwrap();
let mut plugin = SpaceEcho::new(params, 44_100.0);
```

### Batch processing a file

```rust
use std::io::{BufReader, BufWriter};

fn process_wav(input_path: &str, output_path: &str) {
    let ctx    = ProcessContext::new(44_100.0, 512);
    let mut plugin = SpaceEcho::with_defaults(44_100.0);

    // Tune parameters for this batch job.
    plugin.params_mut().delay_time = 400.0;
    plugin.params_mut().feedback   = 0.35;

    // Read → process → write (streaming, constant memory).
    let mut reader = hound::WavReader::open(input_path).unwrap();
    let mut writer = hound::WavWriter::create(output_path, reader.spec()).unwrap();

    let mut buf: Vec<f32> = reader.samples::<f32>()
        .map(|s| s.unwrap())
        .collect();

    for chunk in buf.chunks_mut(512) {
        let mut stream = SignalStream::<512>::silence();
        stream.as_mut_slice()[..chunk.len()].copy_from_slice(chunk);
        plugin.process(&ctx, &mut stream);
        for &s in stream.as_slice() {
            writer.write_sample(s).unwrap();
        }
    }
}
```

### Parameter automation via SPSC

The `GuiBridge` is not required in headless mode.  
Feed parameter changes directly via the SPSC queue if you want real-time automation:

```rust
use gawain_core::spsc;
use gawain_core::ParamUpdate;

let (tx, rx, _queue) = spsc::channel::<ParamUpdate, 64>();

// Control thread — send automation values.
for (i, &val) in automation_curve.iter().enumerate() {
    let _ = tx.try_send(ParamUpdate { param_id: 0, value: val });
    std::thread::sleep(std::time::Duration::from_millis(10));
}

// Audio thread — drain before each block.
rx.drain(|upd| {
    match upd.param_id {
        0 => processor.params_mut().cutoff = upd.value,
        _ => {}
    }
});
```

---

## Mode 3 — Browser / JackDAW (WebAssembly)

The DSP core compiles to `wasm32-unknown-unknown` without `std`.  
Gawain-Script files compile to WASM modules that run inside a Web Audio API `AudioWorkletProcessor`.

### Compile to WASM

```bash
cargo build --target wasm32-unknown-unknown \
  -p my-plugin --release \
  --no-default-features            # enables no_std path in gawain_core
```

Link with `wasm-bindgen` to expose the process function to JavaScript:

```rust
use wasm_bindgen::prelude::*;
use gawain_core::{AudioProcessor, ProcessContext, SignalStream};

static mut PLUGIN: Option<SpaceEcho> = None;
static mut CTX:    Option<ProcessContext> = None;

#[wasm_bindgen]
pub fn init(sample_rate: f32) {
    unsafe {
        PLUGIN = Some(SpaceEcho::with_defaults(sample_rate));
        CTX    = Some(ProcessContext::new(sample_rate, 128));
    }
}

#[wasm_bindgen]
pub fn process(input: &[f32], output: &mut [f32]) {
    unsafe {
        let plugin = PLUGIN.as_mut().unwrap();
        let ctx    = CTX.as_ref().unwrap();
        let mut stream = SignalStream::<128>::silence();
        stream.as_mut_slice().copy_from_slice(&input[..128]);
        plugin.process(ctx, &mut stream);
        output[..128].copy_from_slice(stream.as_slice());
    }
}

#[wasm_bindgen]
pub fn set_param(slot: u32, value: f32) {
    unsafe {
        if let Some(p) = PLUGIN.as_mut() {
            match slot {
                0 => p.params_mut().delay_time = value,
                1 => p.params_mut().feedback   = value,
                _ => {}
            }
        }
    }
}

#[wasm_bindgen]
pub fn get_schema_json() -> String {
    build_schema_json()   // returns the GuiSchema as JSON
}
```

### AudioWorklet integration

```javascript
// worklet.js — runs in the audio thread (no DOM access)
import init, { process, set_param } from './my_plugin.js';

class GawainProcessor extends AudioWorkletProcessor {
  async constructor() {
    super();
    await init();
    this.port.onmessage = ({ data }) => {
      if (data.type === 'set_param') set_param(data.slot, data.value);
    };
  }

  process(inputs, outputs) {
    const input  = inputs[0][0]  ?? new Float32Array(128);
    const output = outputs[0][0] ?? new Float32Array(128);
    process(input, output);
    return true;
  }
}

registerProcessor('gawain-processor', GawainProcessor);
```

### GUI connection in JackDAW mode

```typescript
// main.ts
import { WasmBridge } from '@gawain/ui';

const sab     = new SharedArrayBuffer(8476);  // matches SabLayout.byte_length
const exports = await loadWasmModule();       // your wasm-bindgen loader

exports.init(audioCtx.sampleRate);

const bridge = new WasmBridge(sab, layoutFromWasm, exports);
// Pass `bridge` to the React <App bridge={bridge} />
```

The `AnalysisBuffer` in Rust maps directly onto the `SharedArrayBuffer` —  
the WASM module writes FFT and waveform data each block;  
the React app reads it at 60 fps with zero copies and no locks.

---

## Environment summary

| Feature | DAW / native | Greenknight / headless | JackDAW / WASM |
|---|---|---|---|
| Audio thread | Host-managed | `std::thread` | `AudioWorkletProcessor` |
| GUI | WebView (wry) | None | Browser React app |
| Parameter transport | SPSC + WebSocket | SPSC only | SAB + Atomics |
| Analysis data | AnalysisBuffer → WebSocket JSON | — | AnalysisBuffer → SAB |
| State snapshots | JSON via `serde` | JSON via `serde` | JSON via `wasm_bindgen` |
| Preset storage | File system | File system | localStorage / IndexedDB |
| `std` available | yes | yes | no (`no_std` + `alloc`) |
| Max block size | Host-defined | User-defined | 128 (AudioWorklet) |
