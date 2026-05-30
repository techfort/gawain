# GUI Reference

The `gui` block is an optional section at the bottom of any `.gawain` file.  
Removing it produces a headless plugin with identical audio behaviour.

The GUI system is fully **decoupled** from the DSP core:

- The React frontend knows nothing about Rust or audio processing.
- The Rust host knows nothing about React or HTML.
- They communicate via **JSON over WebSocket** (native plugin) or a **SharedArrayBuffer** (WASM / JackDAW).

---

## Rendering stack

| Layer | Technology | Why |
|---|---|---|
| UI framework | React 18 + TypeScript | Component model maps 1-to-1 to the `LayoutSchema` tree |
| Build tool | Vite | Sub-100 ms HMR; produces a self-contained single-file bundle for WebView embedding |
| Controls | SVG | Resolution-independent at any DPI; arc maths for knobs/gauges is clean in SVG coordinates |
| Visualisations | Canvas 2D | `requestAnimationFrame` loop at 60 fps; zero DOM overhead per frame |
| Theming | CSS Custom Properties | Schema-driven at runtime; no separate bundle per theme |
| Plugin host (native) | `wry` WebView + WebSocket | JSON bridge with auto-reconnect |
| Browser / JackDAW | SharedArrayBuffer + Atomics | Zero-copy real-time analysis data; seqlock prevents torn reads |

---

## Top-level `gui` options

```
gui
    theme: dark          # dark | light | custom
    size: 640x400        # width x height in pixels
    layout: ...          # required: the root layout node
```

| Key | Values | Default | Description |
|---|---|---|---|
| `theme` | `dark`, `light`, `custom` | `dark` | Colour scheme applied as CSS Custom Properties |
| `size` | `<W>x<H>` | `640x400` | Fixed pixel dimensions of the plugin window |
| `layout` | layout node | — | Root layout (see below) |

---

## Layout system

Layouts nest arbitrarily. Every layout node can contain other layout nodes or widget nodes.

### `split(direction)`

Divides the area into a horizontal or vertical row of children.  
Children without a fixed `width` or `height` share the remaining space equally (CSS flexbox).

```
layout: split(horizontal)
    panel "Left"
        width: 240
        ...
    panel "Right"
        ...             # takes remaining width
```

```
layout: split(vertical)
    panel "Top"
        height: 180
        ...
    panel "Bottom"
        ...
```

### `grid(cols=N, rows=M)`

Places children in a CSS Grid with fixed column and row counts.

```
layout: grid(cols=3, rows=2)
    knob cutoff
    knob resonance
    knob drive
    slider dry_wet
    toggle bypass
    level_meter
```

### `panel "Title"`

A named container with an optional header and configurable padding / background.

```
panel "Controls"
    width: 240
    padding: 12
    background: #1a1a2e

    ...children...
```

| Property | Type | Description |
|---|---|---|
| `width` | px | Fixed width; omit to flex-grow |
| `height` | px | Fixed height; omit for natural height |
| `padding` | px | Inner padding |
| `background` | hex color | Override panel background |

### `section "Title"`

A labelled sub-group within a panel. Adds a small header and a hairline separator.

```
section "Filter"
    knob cutoff
    knob resonance
```

Add `collapsible` to make the section collapse on click:

```
section "Advanced"
    collapsible
    ...
```

### `row`

Arranges children horizontally with wrapping.

```
row
    toggle bypass
        label: "Bypass"
    button reset
        label: "Reset"
    digit_display bpm
```

---

## Controls

All controls bind to a parameter by name. The current value and `onChange` are wired automatically by the layout renderer.

---

### `knob <param>`

SVG arc knob. 270° of clockwise travel from 7:30 to 4:30.  
Drag vertically to change value. Hold **Shift** for fine control. **Double-click** to reset to default. **Scroll wheel** supported.

```
knob cutoff
    label: "Cutoff"
    size: large              # small | medium (default) | large
    color: #4ecdc4           # accent color for the active arc
    curve: logarithmic       # linear (default) | logarithmic | exponential | sqrt
    stepped: 4               # discrete positions (omit for continuous)
    show_value: true         # show formatted value below knob
    unit: Hz                 # override unit label
```

| Property | Values | Default |
|---|---|---|
| `label` | string | param name |
| `size` | `small` (44px), `medium` (58px), `large` (76px) | `medium` |
| `color` | hex | theme accent |
| `curve` | `linear`, `logarithmic`, `exponential`, `sqrt` | `linear` |
| `stepped` | integer | — (continuous) |
| `show_value` | `true` / `false` | `false` |

---

### `slider <param>`

Linear slider with a draggable thumb.  
Click anywhere on the track to jump. Scroll wheel supported.

```
slider delay_time
    label: "Delay"
    orientation: horizontal     # horizontal | vertical (default)
    color: #45b7d1
    curve: logarithmic
    length: 150                 # track length in px
    show_value: true
```

---

### `toggle <param>`

Boolean switch. The param's value maps: 0 = off, 1 = on.

```
toggle bypass
    label: "Bypass"
    style: switch               # switch (default) | button | led
    color: #e74c3c
```

| Style | Appearance |
|---|---|
| `switch` | Sliding pill toggle (iOS style) |
| `button` | Outlined button that lights up when active |
| `led` | Small circular LED indicator |

---

### `xy_pad`

Two-dimensional touchpad that simultaneously controls two parameters.  
Drag anywhere on the pad; the crosshair follows your pointer.

```
xy_pad
    x: cutoff
    y: resonance
    label_x: "Cutoff"
    label_y: "Res"
    size: 180               # square size in px
    color: #2ecc71
```

---

### `radio <param>`

Segmented control for stepped parameters. Each segment represents one discrete value.

```
radio filter_type
    label: "Type"
    options: LP, HP, BP, Notch
    style: segmented            # segmented (default) | tabs | buttons
```

| Style | Appearance |
|---|---|
| `segmented` | Pill-shaped group of equal-width segments |
| `tabs` | Flush tabs at the top of a section |
| `buttons` | Individual outlined buttons |

---

### `button <param>`

Momentary or latching action button.

```
button
    label: "Reset"
    action: reset               # trigger | reset | load | save
    color: #e74c3c
```

---

## Displays

Read-only widgets that show the current value of a parameter.

---

### `digit_display <param>`

Seven-segment style numeric display.

```
digit_display frequency
    label: "Hz"
    digits: 5
    decimal: 1
    style: led                  # led | lcd | plain
    unit: Hz
```

| Style | Appearance |
|---|---|
| `led` | Red-on-black seven-segment (classic rack gear) |
| `lcd` | Green-on-dark-green (vintage calculator) |
| `plain` | Minimal monospace text |

---

### `analog_gauge <param>`

Analogue-style meter dial.

```
analog_gauge drive
    label: "Drive"
    style: arc                  # arc | needle | bar
    segments: 10
    size: 80
    color: #ff6b35
```

| Style | Appearance |
|---|---|
| `arc` | Filled arc from 7:30 to current value; value shown as text in centre |
| `needle` | Rotating needle over a segmented track with zone colours (green → yellow → red) |
| `bar` | Horizontal or vertical bar fill |

---

### `level_meter`

Stereo peak + RMS level meter with decaying peak-hold indicators.  
Colour zones: green (0 – −20 dBFS), yellow (−20 – −6 dBFS), red (−6 – 0 dBFS).

```
level_meter
    channels: 2
    peak_hold: true
    decay_ms: 2000
    rms: false
    width: 24
    height: 120
```

---

### `envelope_display`

ADSR curve visualiser — binds four parameters to the A, D, S, R stages.

```
envelope_display
    attack: env_attack
    decay: env_decay
    sustain: env_sustain
    release: env_release
    height: 80
    color: #2ecc71
```

---

## Visualisations

Read from the `AnalysisBuffer` (FFT, waveform, levels) at 60 fps.  
No parameter binding — these display real-time audio data from the DSP thread.

---

### `spectrum_analyser`

Logarithmic frequency spectrum (20 Hz – 20 kHz) with optional gradient fill and peak-hold line.

```
spectrum_analyser
    height: 160
    fft_size: 2048              # 512 | 1024 | 2048
    min_db: -90
    max_db: 0
    smoothing: 0.8              # 0 = instant, 1 = frozen
    fill: true
    color_scheme: fire          # fire | ice | neon | <hex from, hex to>
    show_peaks: true
    show_grid: true
```

**Colour schemes:**

| Name | Gradient |
|---|---|
| `fire` | Dark red → orange → yellow |
| `ice` | Deep blue → cyan → white |
| `neon` | Black background, bright single-colour line |
| `#hex1, #hex2` | Custom gradient from hex1 (top) to hex2 (bottom) |

---

### `waveform`

Scrolling or triggered oscilloscope display.

```
waveform
    height: 80
    duration: 50ms              # how much history to show
    color: #00d4ff
    fill: false
    trigger: rising_edge        # free | rising_edge | falling_edge
```

| Trigger | Behaviour |
|---|---|
| `free` | Continuously scrolling |
| `rising_edge` | Locks display when signal crosses zero upward |
| `falling_edge` | Locks display when signal crosses zero downward |

---

### `oscilloscope`

Two-channel oscilloscope with configurable time and voltage divisions.

```
oscilloscope
    height: 140
    time_div: 2                 # ms per grid division
    volt_div: 0.5               # linear amplitude per grid division
    channels: 2
    color: #ff6b35
```

---

### `phase_meter`

Lissajous / goniometer display for stereo correlation.  
A circle indicates mono; a diagonal line indicates wide stereo; a horizontal smear indicates out-of-phase content.

```
phase_meter
    size: 90
    color: #9b59b6
```

---

## Theming

Themes apply a set of CSS Custom Properties to the root container.

| Variable | Dark default | Role |
|---|---|---|
| `--gw-accent` | `#4ecdc4` | Knob fill, active controls |
| `--gw-bg` | `#0d0d14` | Window background |
| `--gw-surface` | `#1a1a2e` | Panel background |
| `--gw-text` | `#e0e0e8` | Primary text |
| `--gw-text-dim` | `rgba(200,200,220,0.45)` | Labels, secondary text |

Override per-widget using the `color:` property on any control.

---

## Running the GUI

### Development (mock data)

```bash
cd gawain_ui
npm install
npm run dev       # → http://localhost:5173
```

The mock bridge generates animated FFT data and echoes parameter changes back to the UI, so controls respond without a running Rust host.

### Connected to a Rust host

The Rust host sets the WebSocket URL in the WebView via a JavaScript global:

```javascript
window.__GAWAIN_WS_URL__ = "ws://127.0.0.1:9001";
```

The `WebSocketBridge` (`src/bridge/WebSocketBridge.ts`) picks this up automatically and connects. The host sends a `schema` message on connection, and the React app builds the entire layout from it — no code changes required for new plugins.

### WASM / JackDAW

The WASM module allocates the `SharedArrayBuffer`, exports it via `window.__GAWAIN_SAB__`, and the `WasmBridge` (`src/bridge/WasmBridge.ts`) reads analysis data at 60 fps with zero copies.
