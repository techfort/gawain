/// DSP primitive registry for GawainScript.
///
/// Each entry is a [`PrimitiveDef`] that fully describes a GawainScript method
/// call (`.lowpass`, `.delay`, `.saturate`, …): its Rust state type, init
/// expression, codegen emission pattern, and interpreter evaluation logic.
///
/// Adding a new primitive means adding one entry to [`PRIMITIVES`] — nothing
/// else needs to change.
use std::collections::HashMap;
use gawain_core::{BiquadFilter, FilterType, Frequency};
use crate::dsp_state::RingDelay;

// ── Interpreter state ─────────────────────────────────────────────────────────

/// Runtime state owned by the interpreter for one stateful DSP call site.
/// Stateless primitives (`gain`) never allocate a slot in the state pool.
pub enum InterpState {
    Filter(BiquadFilter),
    Delay(Box<RingDelay>),
    /// Waveshaper is mathematically stateless (no sample memory), but occupies
    /// a slot so state-pool indices stay 1-to-1 with codegen state fields.
    Waveshaper,
}

impl InterpState {
    pub fn reset(&mut self) {
        match self {
            Self::Filter(f)  => f.reset(),
            Self::Delay(d)   => d.reset(),
            Self::Waveshaper => {}
        }
    }
}

// ── Primitive descriptor ──────────────────────────────────────────────────────

pub struct PrimitiveDef {
    pub name: &'static str,

    /// Returns the Rust state field type, or `None` if the primitive is
    /// stateless and should not emit a state field.
    /// The `max_delay` argument is `cfg.max_delay_samples`; most primitives
    /// ignore it (only `delay` uses it to size `DelayLine<MAX>`).
    pub state_type: fn(max_delay: usize) -> Option<String>,

    /// Init expression for the state field (ignored when `state_type` → None).
    pub init_expr: &'static str,

    /// Whether the state field needs `.reset()` in the `AudioProcessor::reset`
    /// impl. Stateless primitives and `Waveshaper` set this to `false`.
    pub has_reset: bool,

    /// Emit the Rust expression block for this primitive.
    ///
    /// Arguments: `(recv_code, pre_emitted_scalar_args, state_var, field_name)`
    /// Returns a complete `{ … }` expression string.
    pub emit: fn(recv: &str, args: &[&str], state: &str, field: &str) -> String,

    /// Allocate interpreter state for one call site (`None` → stateless, no
    /// pool slot allocated).
    pub make_state: Option<fn() -> InterpState>,

    /// Evaluate one call site in place.
    ///
    /// Arguments: `(stream, scalar_args, state_slot, sample_rate)`
    /// `state_slot` is `None` for stateless primitives.
    pub eval: fn(
        stream: &mut Vec<f32>,
        args:   &[f32],
        state:  Option<&mut InterpState>,
        sr:     f32,
    ),
}

impl PrimitiveDef {
    pub fn get_state_type(&self, max_delay: usize) -> Option<String> {
        (self.state_type)(max_delay)
    }

    /// Derive the state field name: `_lowpass_0`, `_delay_1`, etc.
    pub fn field_name(&self, idx: usize) -> String {
        format!("_{name}_{idx}", name = self.name)
    }
}

// ── Emit functions ────────────────────────────────────────────────────────────

fn emit_lowpass(recv: &str, args: &[&str], state: &str, field: &str) -> String {
    let cutoff = args.first().copied().unwrap_or("1000.0_f32");
    format!(
        "{{\n            let mut _tmp = ({recv}).clone();\n            \
         {state}.{field}.update(FilterType::Lowpass, Frequency::new({cutoff}), 0.7071_f32, {state}.sample_rate);\n            \
         {state}.{field}.process(&mut _tmp);\n            \
         _tmp\n        }}"
    )
}

fn emit_highpass(recv: &str, args: &[&str], state: &str, field: &str) -> String {
    let cutoff = args.first().copied().unwrap_or("500.0_f32");
    format!(
        "{{\n            let mut _tmp = ({recv}).clone();\n            \
         {state}.{field}.update(FilterType::Highpass, Frequency::new({cutoff}), 0.7071_f32, {state}.sample_rate);\n            \
         {state}.{field}.process(&mut _tmp);\n            \
         _tmp\n        }}"
    )
}

fn emit_delay(recv: &str, args: &[&str], state: &str, field: &str) -> String {
    let time = args.first().copied().unwrap_or("500.0_f32");
    let fb   = args.get(1).copied().unwrap_or("0.5_f32");
    format!(
        "{{\n            let mut _tmp = ({recv}).clone();\n            \
         {state}.{field}.set_delay(Duration::from_ms({time}), {state}.sample_rate);\n            \
         {state}.{field}.process(&mut _tmp, Percentage::new({fb}));\n            \
         _tmp\n        }}"
    )
}

fn emit_gain(recv: &str, args: &[&str], _state: &str, _field: &str) -> String {
    let amount = args.first().copied().unwrap_or("1.0_f32");
    format!("{{ let mut _tmp = ({recv}).clone(); _tmp.apply_gain({amount}); _tmp }}")
}

fn emit_saturate(recv: &str, _args: &[&str], state: &str, field: &str) -> String {
    format!(
        "{{\n            let mut _tmp = ({recv}).clone();\n            \
         for _x in _tmp.as_mut_slice() {{ *_x = {state}.{field}.process_sample(*_x); }}\n            \
         _tmp\n        }}"
    )
}

// ── Eval functions ────────────────────────────────────────────────────────────

fn eval_lowpass(stream: &mut Vec<f32>, args: &[f32], state: Option<&mut InterpState>, sr: f32) {
    if let Some(InterpState::Filter(f)) = state {
        let cutoff = args.first().copied().unwrap_or(2000.0).max(1.0);
        f.update(
            FilterType::Lowpass,
            Frequency::new(cutoff),
            gawain_core::primitives::BUTTERWORTH_Q,
            sr,
        );
        for s in stream.iter_mut() { *s = f.process_sample(*s); }
    }
}

fn eval_highpass(stream: &mut Vec<f32>, args: &[f32], state: Option<&mut InterpState>, sr: f32) {
    if let Some(InterpState::Filter(f)) = state {
        let cutoff = args.first().copied().unwrap_or(500.0).max(1.0);
        f.update(
            FilterType::Highpass,
            Frequency::new(cutoff),
            gawain_core::primitives::BUTTERWORTH_Q,
            sr,
        );
        for s in stream.iter_mut() { *s = f.process_sample(*s); }
    }
}

fn eval_delay(stream: &mut Vec<f32>, args: &[f32], state: Option<&mut InterpState>, sr: f32) {
    if let Some(InterpState::Delay(d)) = state {
        let time_ms  = args.first().copied().unwrap_or(200.0).max(0.0);
        let feedback = args.get(1).copied().unwrap_or(0.0).clamp(0.0, 0.99);
        d.process(stream, time_ms, feedback, sr);
    }
}

fn eval_gain(stream: &mut Vec<f32>, args: &[f32], _state: Option<&mut InterpState>, _sr: f32) {
    let amount = args.first().copied().unwrap_or(1.0);
    for s in stream.iter_mut() { *s *= amount; }
}

fn eval_saturate(stream: &mut Vec<f32>, _args: &[f32], _state: Option<&mut InterpState>, _sr: f32) {
    // Interpreter always uses tanh regardless of the ShapeKind stored in the
    // codegen state field — live mode defaults to soft saturation.
    for s in stream.iter_mut() { *s = s.tanh(); }
}

// ── Registry ──────────────────────────────────────────────────────────────────

static PRIMITIVES: &[PrimitiveDef] = &[
    PrimitiveDef {
        name:       "lowpass",
        state_type: |_| Some("BiquadFilter".to_owned()),
        init_expr:  "BiquadFilter::identity()",
        has_reset:  true,
        emit:       emit_lowpass,
        make_state: Some(|| InterpState::Filter(BiquadFilter::identity())),
        eval:       eval_lowpass,
    },
    PrimitiveDef {
        name:       "highpass",
        state_type: |_| Some("BiquadFilter".to_owned()),
        init_expr:  "BiquadFilter::identity()",
        has_reset:  true,
        emit:       emit_highpass,
        make_state: Some(|| InterpState::Filter(BiquadFilter::identity())),
        eval:       eval_highpass,
    },
    PrimitiveDef {
        name:       "delay",
        state_type: |max| Some(format!("DelayLine<{max}>")),
        init_expr:  "DelayLine::new()",
        has_reset:  true,
        emit:       emit_delay,
        make_state: Some(|| InterpState::Delay(Box::new(RingDelay::new()))),
        eval:       eval_delay,
    },
    PrimitiveDef {
        name:       "gain",
        state_type: |_| None,
        init_expr:  "",
        has_reset:  false,
        emit:       emit_gain,
        make_state: None,
        eval:       eval_gain,
    },
    PrimitiveDef {
        name:       "saturate",
        state_type: |_| Some("Waveshaper".to_owned()),
        init_expr:  "Waveshaper { shape_kind: ShapeKind::Tanh }",
        has_reset:  false,
        emit:       emit_saturate,
        make_state: Some(|| InterpState::Waveshaper),
        eval:       eval_saturate,
    },
];

/// Look up a primitive by its GawainScript method name.
pub fn lookup(name: &str) -> Option<&'static PrimitiveDef> {
    PRIMITIVES.iter().find(|p| p.name == name)
}

/// Returns `true` if `name` is a known GawainScript primitive method.
pub fn is_known(name: &str) -> bool {
    lookup(name).is_some()
}

/// Collect per-primitive state counts from a set of method names as they
/// appear in AST traversal order.  Used by both codegen and interpreter to
/// ensure consistent field/slot indices.
pub fn count_primitives<'a>(
    method_names: impl Iterator<Item = &'a str>,
    max_delay:    usize,
) -> HashMap<&'static str, usize> {
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for name in method_names {
        if let Some(prim) = lookup(name) {
            if prim.get_state_type(max_delay).is_some() {
                *counts.entry(prim.name).or_insert(0) += 1;
            }
        }
    }
    counts
}
