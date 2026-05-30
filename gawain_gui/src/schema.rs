/// JSON-serializable GUI schema that the React frontend bootstraps from.
///
/// The Rust host serialises a `GuiSchema` once at startup and sends it to the
/// WebView.  The React app uses it to build the control surface and to know
/// which parameters exist, their ranges, and how to display them.
use serde::{Deserialize, Serialize};

// ── Top-level schema ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiSchema {
    pub plugin_id:      String,
    pub plugin_name:    String,
    pub version:        String,
    pub theme:          ThemeSchema,
    pub size:           [u32; 2],            // [width, height]
    pub params:         Vec<ParamSchema>,
    pub layout:         LayoutSchema,
    /// SAB byte layout constants so the JS side can map the buffer.
    pub sab_layout:     SabLayout,
}

// ── Theme ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeSchema {
    pub name:         String,       // "dark" | "light" | "custom"
    pub accent:       String,       // hex color
    pub background:   String,
    pub surface:      String,
    pub text:         String,
    pub text_dim:     String,
}

impl ThemeSchema {
    pub fn dark() -> Self {
        Self {
            name:       "dark".into(),
            accent:     "#4ecdc4".into(),
            background: "#0d0d14".into(),
            surface:    "#1a1a2e".into(),
            text:       "#e0e0e8".into(),
            text_dim:   "rgba(200,200,220,0.45)".into(),
        }
    }

    pub fn light() -> Self {
        Self {
            name:       "light".into(),
            accent:     "#2d6a8f".into(),
            background: "#f0f2f5".into(),
            surface:    "#ffffff".into(),
            text:       "#1a1a2e".into(),
            text_dim:   "rgba(26,26,46,0.55)".into(),
        }
    }
}

// ── Parameters ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSchema {
    pub id:       String,    // matches the name in `params` block
    pub label:    String,
    pub min:      f32,
    pub max:      f32,
    pub default:  f32,
    pub unit:     String,
    pub curve:    CurveSchema,
    pub stepped:  Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CurveSchema {
    Linear,
    Logarithmic,
    Exponential { exponent: f32 },
    SquareRoot,
}

impl CurveSchema {
    /// Map a normalised [0,1] value to the param's raw value range.
    pub fn denormalize(&self, t: f32, min: f32, max: f32) -> f32 {
        let shaped = match self {
            CurveSchema::Linear              => t,
            CurveSchema::Logarithmic         => {
                let log_min = (min.max(1e-6)).ln();
                let log_max = (max.max(1e-6)).ln();
                (log_min + t * (log_max - log_min)).exp()
            }
            CurveSchema::Exponential { exponent } => t.powf(*exponent),
            CurveSchema::SquareRoot            => t.sqrt(),
        };
        min + shaped * (max - min)
    }

    /// Map a raw value to normalised [0,1].
    pub fn normalize(&self, v: f32, min: f32, max: f32) -> f32 {
        let linear = (v - min) / (max - min).max(1e-10);
        match self {
            CurveSchema::Linear              => linear.clamp(0.0, 1.0),
            CurveSchema::Logarithmic         => {
                let log_min = (min.max(1e-6)).ln();
                let log_max = (max.max(1e-6)).ln();
                let log_v   = (v.max(1e-6)).ln();
                ((log_v - log_min) / (log_max - log_min)).clamp(0.0, 1.0)
            }
            CurveSchema::Exponential { exponent } => linear.clamp(0.0, 1.0).powf(1.0 / exponent),
            CurveSchema::SquareRoot           => linear.clamp(0.0, 1.0).powi(2),
        }
    }
}

// ── Layout (a simplified, serializable mirror of gui_ast::LayoutNode) ─────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutSchema {
    Split    { direction: String, children: Vec<LayoutSchema> },
    Grid     { cols: u32, rows: u32, children: Vec<LayoutSchema> },
    Panel    { title: Option<String>, width: Option<u32>, height: Option<u32>, padding: Option<u32>, children: Vec<LayoutSchema> },
    Section  { title: String, collapsible: bool, children: Vec<LayoutSchema> },
    Row      { children: Vec<LayoutSchema> },
    Stack    { children: Vec<LayoutSchema> },
    // Controls
    Knob     { param: String, label: Option<String>, size: String, color: Option<String>, curve: String, stepped: Option<u32>, show_value: bool },
    Slider   { param: String, label: Option<String>, orientation: String, color: Option<String>, curve: String, show_value: bool },
    Toggle   { param: String, label: Option<String>, style: String, color: Option<String> },
    Button   { param: Option<String>, label: String, action: String, color: Option<String> },
    XYPad   { param_x: String, param_y: String, label_x: Option<String>, label_y: Option<String>, size: Option<u32> },
    Radio    { param: String, label: Option<String>, options: Vec<String>, style: String },
    // Displays
    DigitDisplay   { param: Option<String>, label: Option<String>, digits: u32, decimal: u32, style: String, unit: Option<String> },
    AnalogGauge    { param: Option<String>, label: Option<String>, style: String, segments: u32, size: Option<u32> },
    LevelMeter     { channels: u32, peak_hold: bool, decay_ms: u32, rms: bool, width: Option<u32>, height: Option<u32> },
    EnvelopeDisplay { attack: Option<String>, decay: Option<String>, sustain: Option<String>, release: Option<String>, height: Option<u32> },
    // Visualisations
    SpectrumAnalyser { height: Option<u32>, fft_size: u32, min_db: f32, max_db: f32, smoothing: f32, fill: bool, color_scheme: String, show_peaks: bool, show_grid: bool },
    Waveform         { height: Option<u32>, duration_ms: f32, fill: bool, trigger: String },
    Oscilloscope     { height: Option<u32>, time_div: f32, channels: u32 },
    PhaseMeter       { size: Option<u32> },
}

// ── SharedArrayBuffer layout ──────────────────────────────────────────────────

/// Byte offsets and sizes for the SharedArrayBuffer that carries real-time
/// analysis data from the DSP thread to the React GUI.
///
/// The GUI reads this buffer at 60 fps using `Float32Array`/`Int32Array` views.
/// The Rust side writes it lock-free using `AtomicU32` (f32 bits) stores.
///
/// Layout (all f32, little-endian):
/// ```text
/// [0]       sequence counter (u32 as f32 bits; odd = in-flight write)
/// [1]       fft_size  (u32 as f32 bits)
/// [2..1026] fft_magnitudes[1024] (f32 linear 0-1)
/// [1026]    waveform_size (u32 as f32 bits)
/// [1027..2051] waveform[1024] (f32, -1 to 1)
/// [2051]    level_l   (f32 RMS linear)
/// [2052]    level_r
/// [2053]    peak_l    (f32 peak linear, with hold)
/// [2054]    peak_r
/// [2055..2119] param_values[64] (f32 normalised 0-1)
/// Total: 2119 * 4 = 8476 bytes
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SabLayout {
    pub byte_length:          usize,
    pub slot_sequence:        usize,
    pub slot_fft_size:        usize,
    pub slot_fft_start:       usize,
    pub fft_bins:             usize,
    pub slot_waveform_size:   usize,
    pub slot_waveform_start:  usize,
    pub waveform_samples:     usize,
    pub slot_level_l:         usize,
    pub slot_level_r:         usize,
    pub slot_peak_l:          usize,
    pub slot_peak_r:          usize,
    pub slot_params_start:    usize,
    pub max_params:           usize,
}

impl Default for SabLayout {
    fn default() -> Self {
        Self {
            byte_length:         8476,
            slot_sequence:       0,
            slot_fft_size:       1,
            slot_fft_start:      2,
            fft_bins:            1024,
            slot_waveform_size:  1026,
            slot_waveform_start: 1027,
            waveform_samples:    1024,
            slot_level_l:        2051,
            slot_level_r:        2052,
            slot_peak_l:         2053,
            slot_peak_r:         2054,
            slot_params_start:   2055,
            max_params:          64,
        }
    }
}

// ── GUI ↔ DSP event protocol ──────────────────────────────────────────────────

/// Messages sent from the React GUI to the Rust host.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuiToHost {
    /// User moved a control — normalised value [0, 1].
    ParamChange  { param_id: String, value: f32 },
    /// User began gesture (mouse down) — for undo grouping.
    BeginGesture { param_id: String },
    /// User ended gesture (mouse up).
    EndGesture   { param_id: String },
    /// Request the full state snapshot (e.g. on reconnect).
    RequestState,
    /// Reset a single parameter to its default.
    ResetParam   { param_id: String },
    /// Load / save preset.
    LoadPreset   { name: String },
    SavePreset   { name: String },
}

/// Messages sent from the Rust host to the React GUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostToGui {
    /// Full state dump on startup or reconnect.
    StateSnapshot { params: Vec<ParamValueSnapshot> },
    /// Incremental update for a single param (e.g. automation playback).
    ParamUpdate   { param_id: String, value: f32 },
    /// Host transport info.
    Transport     { bpm: f32, playing: bool, pos_samples: u64 },
    /// Schema message (sent first on connection).
    Schema        { schema: GuiSchema },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamValueSnapshot {
    pub param_id: String,
    pub value:    f32,       // normalised 0-1
    pub raw:      f32,       // actual value in param units
}
