use crate::gui_ast;

/// Complete parsed representation of a `.gawain` script.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub meta:            MetaBlock,
    pub params:          Vec<ParamDef>,
    pub process_unified: Option<ProcessBlock>,
    pub process_stereo:  Option<StereoBlock>,
    /// Optional GUI layout definition.  Absence = headless plugin.
    pub gui:             Option<gui_ast::GuiDef>,
}

// ── Meta ──────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct MetaBlock {
    pub name:    String,
    pub author:  String,
    pub version: String,
}

impl Default for MetaBlock {
    fn default() -> Self {
        Self {
            name:    String::from("Unnamed"),
            author:  String::from("Unknown"),
            version: String::from("0.1.0"),
        }
    }
}

// ── Params ────────────────────────────────────────────────────────────────────

/// A single parameter declaration.
///
/// Example script line:
/// ```text
/// time: 500ms [10ms..2000ms step 10ms]
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDef {
    pub name:    String,
    pub default: ParamValue,
    pub min:     ParamValue,
    pub max:     ParamValue,
    pub step:    Option<ParamValue>,
    pub unit:    AudioUnit,
}

/// A numeric value with an optional SI-style audio unit.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamValue {
    pub number: f64,
    pub unit:   AudioUnit,
}

impl ParamValue {
    pub fn dimensionless(n: f64) -> Self {
        Self { number: n, unit: AudioUnit::None }
    }
}

/// Audio-domain unit suffix parsed from the DSL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioUnit {
    Hz,
    Ms,
    Seconds,
    Percent,
    Db,
    Semitones,
    None,
}

impl AudioUnit {
    pub fn from_str(s: &str) -> Self {
        match s {
            "Hz" | "hz" => Self::Hz,
            "ms" | "MS" => Self::Ms,
            "s"  | "S"  => Self::Seconds,
            "%"          => Self::Percent,
            "dB" | "db" | "DB" => Self::Db,
            "st" | "semitones" => Self::Semitones,
            _            => Self::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hz        => "Hz",
            Self::Ms        => "ms",
            Self::Seconds   => "s",
            Self::Percent   => "%",
            Self::Db        => "dB",
            Self::Semitones => "st",
            Self::None      => "",
        }
    }

    /// Whether this unit maps to a `Frequency` in gawain_core.
    pub fn is_frequency(self) -> bool { matches!(self, Self::Hz) }
    pub fn is_duration(self)   -> bool { matches!(self, Self::Ms | Self::Seconds) }
    pub fn is_percent(self)    -> bool { matches!(self, Self::Percent) }
    pub fn is_db(self)         -> bool { matches!(self, Self::Db) }
}

// ── Expressions ───────────────────────────────────────────────────────────────

/// An expression in the body of a process block.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// Numeric literal: `500.0`, `0.5`
    Literal(f64),
    /// Identifier reference: `input`, `time`, `feedback`
    Ident(String),
    /// Method call: `expr.lowpass(cutoff)` or `expr.delay(time, feedback)`
    MethodCall {
        receiver: Box<Expr>,
        method:   String,
        args:     Vec<Expr>,
    },
    /// Free function call: `oscillator(Sine, freq)`, `mix(a, b, t)`
    FuncCall {
        name: String,
        args: Vec<Expr>,
    },
    /// Binary operation: `time * 1.1`, `a + b`
    BinOp {
        op:    BinOp,
        left:  Box<Expr>,
        right: Box<Expr>,
    },
    /// Unary negation: `-x`
    Neg(Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add, Sub, Mul, Div, Pow,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Pow => "**",
        }
    }
}

// ── Process blocks ────────────────────────────────────────────────────────────

/// A statement within a process block.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `result = expr`
    Assign { target: String, value: Expr },
    /// `return expr` or `return expr_l, expr_r` for stereo
    Return(Vec<Expr>),
    /// Bare expression (side-effect call)
    Expr(Expr),
}

/// `process_unified(input) ...`
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessBlock {
    pub input_name: String,
    pub body:       Vec<Stmt>,
}

/// `process_stereo(input_L, input_R) ...`
#[derive(Debug, Clone, PartialEq)]
pub struct StereoBlock {
    pub input_l: String,
    pub input_r: String,
    pub body:    Vec<Stmt>,
}

// ── Well-known DSP calls used by codegen ─────────────────────────────────────

/// Classifies an `Expr::MethodCall` as either a registry-known DSP primitive
/// or an unrecognised method.  Codegen and the interpreter dispatch through
/// the [`crate::registry`] directly; this enum is used by higher-level tooling
/// (linting, documentation generation) that needs to distinguish the two cases
/// without pulling in all of the codegen machinery.
#[derive(Debug, Clone, PartialEq)]
pub enum DspCall {
    /// A primitive registered in [`crate::registry`].
    Known   { name: String, args: Vec<Expr> },
    /// A method call not present in the registry.
    Unknown { method: String, args: Vec<Expr> },
}

impl DspCall {
    pub fn from_method(method: &str, args: Vec<Expr>) -> Self {
        if crate::registry::is_known(method) || method == "mix" {
            Self::Known { name: method.to_owned(), args }
        } else {
            Self::Unknown { method: method.to_owned(), args }
        }
    }
}
