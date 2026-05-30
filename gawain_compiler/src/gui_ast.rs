/// AST for the `gui` block in Gawain-Script.
///
/// # DSL Reference
///
/// A `gui` block is an optional top-level section that describes the visual
/// layout of a plugin's control surface.  It is completely decoupled from the
/// DSP process blocks — removing it produces a headless plugin with identical
/// audio behaviour.
///
/// ## Full syntax example
/// ```text
/// gui
///     theme: dark
///     size: 640x400
///
///     layout: split(horizontal)
///
///         panel "Controls"
///             width: 220
///
///             section "Oscillator"
///                 knob frequency
///                     label: "Frequency"
///                     curve: logarithmic
///                     size: large
///                     color: #4ecdc4
///
///                 row
///                     toggle bypass
///                         label: "Bypass"
///                     button reset
///                         label: "Reset"
///
///             section "Filter"
///                 xy_pad
///                     x: cutoff
///                     y: resonance
///
///                 slider delay_time
///                     label: "Time"
///                     orientation: horizontal
///
///         panel "Analysis"
///             spectrum_analyser
///                 height: 180
///                 fft_size: 2048
///                 min_db: -90
///                 max_db: 0
///                 smoothing: 0.75
///                 color_scheme: fire
///
///             waveform
///                 height: 80
///                 duration: 50ms
///                 trigger: rising_edge
///
///             row
///                 level_meter
///                     channels: 2
///                     peak_hold: true
///
///                 analog_gauge output_gain
///                     style: arc
///
///                 digit_display frequency
///                     digits: 5
///                     decimal: 1
/// ```

// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct GuiDef {
    pub theme:  Theme,
    pub size:   (u32, u32),
    pub layout: LayoutNode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
    Custom(String), // path to CSS file
}

impl Default for Theme {
    fn default() -> Self { Theme::Dark }
}

// ── Layout nodes ──────────────────────────────────────────────────────────────

/// Every element in the GUI tree is a `LayoutNode`.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutNode {
    // ── Structural ──────────────────────────────────────────────────────────
    Split    { direction: Direction, children: Vec<LayoutNode> },
    Grid     { cols: u32, rows: u32, children: Vec<LayoutNode> },
    Panel    { title: Option<String>, props: PanelProps, children: Vec<LayoutNode> },
    Section  { title: String, collapsible: bool, children: Vec<LayoutNode> },
    Row      { children: Vec<LayoutNode> },
    Stack    { children: Vec<LayoutNode> },

    // ── Interactive controls (bound to a param by name) ─────────────────────
    Knob     (KnobDef),
    Slider   (SliderDef),
    Toggle   (ToggleDef),
    Button   (ButtonDef),
    XYPad   (XYPadDef),
    Radio    (RadioDef),

    // ── Read-out displays (optionally bound to a param) ─────────────────────
    DigitDisplay  (DigitDisplayDef),
    AnalogGauge   (AnalogGaugeDef),
    LevelMeter    (LevelMeterDef),
    EnvelopeDisplay(EnvelopeDisplayDef),

    // ── Real-time visualisations (read from analysis buffer, no param) ──────
    SpectrumAnalyser(SpectrumAnalyserDef),
    Waveform        (WaveformDef),
    Oscilloscope    (OscilloscopeDef),
    PhaseMeter      (PhaseMeterDef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction { Horizontal, Vertical }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PanelProps {
    pub width:      Option<u32>,  // fixed px; omit = flex-grow
    pub height:     Option<u32>,
    pub padding:    Option<u32>,
    pub background: Option<String>,
}

// ── Control definitions ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct KnobDef {
    pub param:        String,
    pub label:        Option<String>,
    pub size:         KnobSize,
    pub color:        Option<String>,
    pub curve:        Curve,
    pub stepped:      Option<u32>,     // snaps to N discrete positions
    pub show_value:   bool,
    pub unit_display: Option<String>,  // override unit label
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnobSize { Small, Medium, Large }
impl Default for KnobSize { fn default() -> Self { KnobSize::Medium } }

#[derive(Debug, Clone, PartialEq)]
pub struct SliderDef {
    pub param:       String,
    pub label:       Option<String>,
    pub orientation: Orientation,
    pub color:       Option<String>,
    pub curve:       Curve,
    pub show_value:  bool,
    pub length:      Option<u32>,  // px
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation { Horizontal, Vertical }
impl Default for Orientation { fn default() -> Self { Orientation::Vertical } }

#[derive(Debug, Clone, PartialEq)]
pub struct ToggleDef {
    pub param:  String,
    pub label:  Option<String>,
    pub color:  Option<String>,
    pub style:  ToggleStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleStyle { Switch, Button, Led }
impl Default for ToggleStyle { fn default() -> Self { ToggleStyle::Switch } }

#[derive(Debug, Clone, PartialEq)]
pub struct ButtonDef {
    pub param:  Option<String>,  // None = trigger-only (momentary)
    pub label:  String,
    pub color:  Option<String>,
    pub action: ButtonAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ButtonAction { Trigger, Reset, Load, Save }

#[derive(Debug, Clone, PartialEq)]
pub struct XYPadDef {
    pub param_x:  String,
    pub param_y:  String,
    pub label_x:  Option<String>,
    pub label_y:  Option<String>,
    pub color:    Option<String>,
    pub size:     Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RadioDef {
    pub param:   String,
    pub label:   Option<String>,
    pub options: Vec<String>,
    pub style:   RadioStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioStyle { Tabs, Buttons, Segmented }
impl Default for RadioStyle { fn default() -> Self { RadioStyle::Segmented } }

// ── Display definitions ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct DigitDisplayDef {
    pub param:   Option<String>,
    pub label:   Option<String>,
    pub digits:  u32,
    pub decimal: u32,
    pub style:   DigitStyle,
    pub unit:    Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigitStyle { Led, Lcd, Plain }
impl Default for DigitStyle { fn default() -> Self { DigitStyle::Led } }

#[derive(Debug, Clone, PartialEq)]
pub struct AnalogGaugeDef {
    pub param:    Option<String>,
    pub label:    Option<String>,
    pub style:    GaugeStyle,
    pub segments: u32,
    pub color:    Option<String>,
    pub size:     Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaugeStyle { Arc, Needle, Bar }
impl Default for GaugeStyle { fn default() -> Self { GaugeStyle::Arc } }

#[derive(Debug, Clone, PartialEq)]
pub struct LevelMeterDef {
    pub channels:  u32,
    pub peak_hold: bool,
    pub decay_ms:  u32,
    pub rms:       bool,
    pub width:     Option<u32>,
    pub height:    Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvelopeDisplayDef {
    pub param_attack:   Option<String>,
    pub param_decay:    Option<String>,
    pub param_sustain:  Option<String>,
    pub param_release:  Option<String>,
    pub color:          Option<String>,
    pub height:         Option<u32>,
}

// ── Visualisation definitions ─────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumAnalyserDef {
    pub height:       Option<u32>,
    pub fft_size:     u32,
    pub min_db:       f32,
    pub max_db:       f32,
    pub smoothing:    f32,  // 0.0–1.0
    pub fill:         bool,
    pub color_scheme: ColorScheme,
    pub show_peaks:   bool,
    pub show_grid:    bool,
}

impl Default for SpectrumAnalyserDef {
    fn default() -> Self {
        Self {
            height: None, fft_size: 2048, min_db: -90.0, max_db: 0.0,
            smoothing: 0.75, fill: true, color_scheme: ColorScheme::Fire,
            show_peaks: true, show_grid: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaveformDef {
    pub height:    Option<u32>,
    pub duration:  f32,         // milliseconds of history
    pub color:     Option<String>,
    pub fill:      bool,
    pub trigger:   WaveformTrigger,
}

impl Default for WaveformDef {
    fn default() -> Self {
        Self { height: None, duration: 50.0, color: None, fill: false,
               trigger: WaveformTrigger::Free }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveformTrigger { Free, RisingEdge, FallingEdge }

#[derive(Debug, Clone, PartialEq)]
pub struct OscilloscopeDef {
    pub height:     Option<u32>,
    pub time_div:   f32,    // ms per division
    pub volt_div:   f32,    // linear per division
    pub color:      Option<String>,
    pub channels:   u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhaseMeterDef {
    pub size:  Option<u32>,
    pub color: Option<String>,
}

// ── Shared value types ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Linear,
    Logarithmic,
    Exponential(f32),  // exponent
    SquareRoot,
}

impl Default for Curve {
    fn default() -> Self { Curve::Linear }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorScheme {
    Fire,       // red–orange–yellow
    Ice,        // blue–cyan–white
    Neon,       // dark bg + bright line
    Gradient(String, String), // from, to hex colors
    Solid(String),
}
