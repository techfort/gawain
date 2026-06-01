// Helpers for codegen.rs extracted for clarity
use crate::ast::{AudioUnit, ParamDef};

pub fn sanitize_ident(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if cap_next { out.extend(c.to_uppercase()); cap_next = false; }
            else        { out.push(c); }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() { out.push_str("Plugin"); }
    out
}

pub fn param_rust_type(unit: AudioUnit) -> &'static str {
    match unit {
        AudioUnit::Hz      => "f32", // Frequency stored as raw f32 for SPSC compatibility
        AudioUnit::Ms      => "f32",
        AudioUnit::Seconds => "f32",
        AudioUnit::Percent => "f32",
        AudioUnit::Db      => "f32",
        AudioUnit::Semitones | AudioUnit::None => "f32",
    }
}

pub fn param_init_expr(p: &ParamDef) -> String {
    match p.unit {
        AudioUnit::Percent => format!("{}_f32", p.default.number / 100.0),
        _                  => format!("{}_f32", p.default.number),
    }
}
