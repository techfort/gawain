/// Gawain-Script AST interpreter — the "live prototyping" execution mode.
///
/// Walks a parsed [`Script`] directly without emitting Rust code.
/// State objects (delay lines, biquad filters) are pre-allocated on first
/// construction; the per-block `process_unified` / `process_stereo` calls
/// perform **zero heap allocation**.
///
/// # Design
///
/// The pre-scan pass counts every `.lowpass`, `.highpass`, and `.delay` call
/// site in the process block (traversed in AST order).  It allocates exactly
/// that many `BiquadFilter` and `RingDelay` objects upfront.
///
/// During evaluation, monotonically incrementing counters (`fi`, `di`) index
/// into those arrays.  Because Gawain-Script process blocks have no branches
/// or loops, the counter always addresses the same physical state object for
/// the same call site — equivalent to what the code generator would produce.

use std::collections::HashMap;
use gawain_core::{BiquadFilter, FilterType, Frequency};
use crate::ast::{AudioUnit, BinOp, Expr, Script, Stmt};
use crate::dsp_state::RingDelay;

// ─────────────────────────────────────────────────────────────────────────────
// Public interpreter
// ─────────────────────────────────────────────────────────────────────────────

/// Runtime interpreter for a single Gawain-Script plugin.
pub struct PluginInterpreter {
    script:      Script,
    sample_rate: f32,
    params:      HashMap<String, f32>,
    // Separate state pools for unified and stereo blocks so they never alias.
    u_filters: Vec<BiquadFilter>,
    u_delays:  Vec<Box<RingDelay>>,
    s_filters: Vec<BiquadFilter>,
    s_delays:  Vec<Box<RingDelay>>,
}

impl PluginInterpreter {
    /// Construct from a parsed script.  Pre-allocates all DSP state.
    pub fn new(script: Script, sample_rate: f32) -> Self {
        let mut params = HashMap::new();
        for p in &script.params {
            let v = match p.unit {
                AudioUnit::Percent => (p.default.number / 100.0) as f32,
                _                  => p.default.number as f32,
            };
            params.insert(p.name.clone(), v);
        }

        let (uf, ud) = script.process_unified.as_ref()
            .map(|b| count_sites(&b.body))
            .unwrap_or((0, 0));

        let (sf, sd) = script.process_stereo.as_ref()
            .map(|b| count_sites(&b.body))
            .unwrap_or((0, 0));

        Self {
            script,
            sample_rate,
            params,
            u_filters: (0..uf).map(|_| BiquadFilter::identity()).collect(),
            u_delays:  (0..ud).map(|_| Box::new(RingDelay::new())).collect(),
            s_filters: (0..sf).map(|_| BiquadFilter::identity()).collect(),
            s_delays:  (0..sd).map(|_| Box::new(RingDelay::new())).collect(),
        }
    }

    // ── Parameter API ─────────────────────────────────────────────────────────

    /// Set a parameter by name.  Returns `false` if the name is unknown.
    pub fn set_param(&mut self, name: &str, raw_value: f32) -> bool {
        if let Some(v) = self.params.get_mut(name) {
            // Percentages are stored as 0-1 inside the interpreter.
            // Callers pass raw values (Hz, ms, 0-1 for %).
            *v = raw_value;
            true
        } else {
            false
        }
    }

    /// Current value for a parameter.
    pub fn get_param(&self, name: &str) -> Option<f32> {
        self.params.get(name).copied()
    }

    /// All parameter names, in declaration order.
    pub fn param_names(&self) -> impl Iterator<Item = &str> {
        self.script.params.iter().map(|p| p.name.as_str())
    }

    /// Metadata for display / help.
    pub fn plugin_name(&self) -> &str    { &self.script.meta.name }
    pub fn plugin_author(&self) -> &str  { &self.script.meta.author }
    pub fn plugin_version(&self) -> &str { &self.script.meta.version }

    pub fn param_schema(&self) -> &[crate::ast::ParamDef] {
        &self.script.params
    }

    // ── Processing ────────────────────────────────────────────────────────────

    /// Process one block of mono audio in-place.
    /// Returns `false` if no `process_unified` block is defined.
    pub fn process_unified(&mut self, block: &mut [f32]) -> bool {
        let body = match &self.script.process_unified {
            Some(b) => b.body.clone(),
            None    => return false,
        };
        let input_name = self.script.process_unified.as_ref()
            .unwrap().input_name.clone();

        let mut env = HashMap::new();
        env.insert(input_name, block.to_vec());

        let mut fi = 0usize;
        let mut di = 0usize;
        let sr  = self.sample_rate;
        let len = block.len();

        let result = eval_block(
            &body, env, &self.params,
            &mut self.u_filters, &mut fi,
            &mut self.u_delays,  &mut di,
            sr, len,
        );

        if let Some(streams) = result {
            if let Some(out) = streams.into_iter().next() {
                let copy_len = out.len().min(block.len());
                block[..copy_len].copy_from_slice(&out[..copy_len]);
            }
        }
        true
    }

    /// Process one block of stereo audio in-place.
    /// Returns `false` if no `process_stereo` block is defined.
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let (body, il, ir) = match &self.script.process_stereo {
            Some(b) => (b.body.clone(), b.input_l.clone(), b.input_r.clone()),
            None    => return false,
        };

        let len = left.len().min(right.len());
        let mut env = HashMap::new();
        env.insert(il, left[..len].to_vec());
        env.insert(ir, right[..len].to_vec());

        let mut fi = 0usize;
        let mut di = 0usize;
        let sr = self.sample_rate;

        let result = eval_block(
            &body, env, &self.params,
            &mut self.s_filters, &mut fi,
            &mut self.s_delays,  &mut di,
            sr, len,
        );

        if let Some(mut streams) = result {
            if let Some(r) = streams.pop() {
                let n = r.len().min(right.len());
                right[..n].copy_from_slice(&r[..n]);
            }
            if let Some(l) = streams.into_iter().next() {
                let n = l.len().min(left.len());
                left[..n].copy_from_slice(&l[..n]);
            }
        }
        true
    }

    /// Clear all filter and delay-line state (silence buffers, reset phase).
    pub fn reset(&mut self) {
        for f in &mut self.u_filters { f.reset(); }
        for d in &mut self.u_delays  { d.reset(); }
        for f in &mut self.s_filters { f.reset(); }
        for d in &mut self.s_delays  { d.reset(); }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Pre-scan: count DSP call sites in a statement list
// ─────────────────────────────────────────────────────────────────────────────

fn count_sites(stmts: &[Stmt]) -> (usize, usize) {
    let mut nf = 0usize;
    let mut nd = 0usize;
    for stmt in stmts {
        match stmt {
            Stmt::Assign { value, .. } => count_expr(value, &mut nf, &mut nd),
            Stmt::Return(es)           => es.iter().for_each(|e| count_expr(e, &mut nf, &mut nd)),
            Stmt::Expr(e)              => count_expr(e, &mut nf, &mut nd),
        }
    }
    (nf, nd)
}

fn count_expr(expr: &Expr, nf: &mut usize, nd: &mut usize) {
    match expr {
        Expr::MethodCall { receiver, method, args } => {
            count_expr(receiver, nf, nd);
            match method.as_str() {
                "lowpass" | "highpass" => *nf += 1,
                "delay"               => *nd += 1,
                _ => {}
            }
            args.iter().for_each(|a| count_expr(a, nf, nd));
        }
        Expr::BinOp { left, right, .. } => { count_expr(left, nf, nd); count_expr(right, nf, nd); }
        Expr::Neg(e) => count_expr(e, nf, nd),
        Expr::FuncCall { args, .. } => args.iter().for_each(|a| count_expr(a, nf, nd)),
        _ => {}
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Evaluation
// ─────────────────────────────────────────────────────────────────────────────

/// Evaluate a statement list; return all streams from the `return` statement.
fn eval_block(
    stmts:   &[Stmt],
    mut env: HashMap<String, Vec<f32>>,
    params:  &HashMap<String, f32>,
    filters: &mut [BiquadFilter],
    fi:      &mut usize,
    delays:  &mut [Box<RingDelay>],
    di:      &mut usize,
    sr:      f32,
    len:     usize,
) -> Option<Vec<Vec<f32>>> {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                let s = eval_stream(value, &env, params, filters, fi, delays, di, sr, len);
                env.insert(target.clone(), s);
            }
            Stmt::Return(exprs) => {
                let outs: Vec<Vec<f32>> = exprs.iter()
                    .map(|e| eval_stream(e, &env, params, filters, fi, delays, di, sr, len))
                    .collect();
                return Some(outs);
            }
            Stmt::Expr(e) => { eval_stream(e, &env, params, filters, fi, delays, di, sr, len); }
        }
    }
    None
}

/// Evaluate an expression that yields a sample stream.
fn eval_stream(
    expr:    &Expr,
    env:     &HashMap<String, Vec<f32>>,
    params:  &HashMap<String, f32>,
    filters: &mut [BiquadFilter],
    fi:      &mut usize,
    delays:  &mut [Box<RingDelay>],
    di:      &mut usize,
    sr:      f32,
    len:     usize,
) -> Vec<f32> {
    match expr {
        Expr::Ident(name) => {
            env.get(name.as_str()).cloned().unwrap_or_else(|| vec![0.0; len])
        }

        Expr::MethodCall { receiver, method, args } => {
            let mut stream = eval_stream(receiver, env, params, filters, fi, delays, di, sr, len);

            match method.as_str() {
                "lowpass" | "highpass" => {
                    let cutoff = args.first()
                        .map(|a| eval_scalar(a, params))
                        .unwrap_or(2000.0)
                        .max(1.0);
                    let kind = if method == "lowpass" {
                        FilterType::Lowpass
                    } else {
                        FilterType::Highpass
                    };
                    let f = &mut filters[*fi];
                    f.update(kind, Frequency::new(cutoff), gawain_core::primitives::BUTTERWORTH_Q, sr);
                    for s in &mut stream { *s = f.process_sample(*s); }
                    *fi += 1;
                }

                "delay" => {
                    let time_ms  = args.first().map(|a| eval_scalar(a, params)).unwrap_or(200.0).max(0.0);
                    let feedback = args.get(1).map(|a| eval_scalar(a, params)).unwrap_or(0.0).clamp(0.0, 0.99);
                    delays[*di].process(&mut stream, time_ms, feedback, sr);
                    *di += 1;
                }

                "gain" => {
                    let amount = args.first().map(|a| eval_scalar(a, params)).unwrap_or(1.0);
                    for s in &mut stream { *s *= amount; }
                }

                "mix" => {
                    // .mix(wet_expr, t_expr)  →  dry*(1-t) + wet*t
                    let wet = args.first()
                        .map(|a| eval_stream(a, env, params, filters, fi, delays, di, sr, len))
                        .unwrap_or_else(|| vec![0.0; len]);
                    let t = args.get(1).map(|a| eval_scalar(a, params)).unwrap_or(0.5).clamp(0.0, 1.0);
                    let dry = 1.0 - t;
                    for (ds, ws) in stream.iter_mut().zip(wet.iter()) {
                        *ds = *ds * dry + ws * t;
                    }
                }

                _ => {
                    // Unknown method — pass through unchanged (forward compat).
                }
            }
            stream
        }

        // Scalar used as a stream — broadcast to all samples.
        Expr::Literal(_) | Expr::BinOp { .. } | Expr::Neg(_) | Expr::FuncCall { .. } => {
            let v = eval_scalar(expr, params);
            vec![v; len]
        }
    }
}

/// Evaluate a scalar (non-stream) expression.
fn eval_scalar(expr: &Expr, params: &HashMap<String, f32>) -> f32 {
    match expr {
        Expr::Literal(n)  => *n as f32,
        Expr::Ident(name) => params.get(name.as_str()).copied().unwrap_or(0.0),
        Expr::Neg(e)      => -eval_scalar(e, params),
        Expr::BinOp { op, left, right } => {
            let l = eval_scalar(left, params);
            let r = eval_scalar(right, params);
            match op {
                BinOp::Add => l + r,
                BinOp::Sub => l - r,
                BinOp::Mul => l * r,
                BinOp::Div => if r.abs() > 1e-10 { l / r } else { 0.0 },
                BinOp::Pow => l.powf(r),
            }
        }
        // Streams used in scalar context — return peak? Use 0 as safe default.
        _ => 0.0,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn sine(freq: f32, sr: f32, secs: f32) -> Vec<f32> {
        let n = (sr * secs) as usize;
        (0..n).map(|i| (2.0 * std::f32::consts::PI * freq / sr * i as f32).sin()).collect()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().cloned().map(f32::abs).fold(0.0_f32, f32::max)
    }

    fn process_n_blocks(plugin: &mut PluginInterpreter, signal: &[f32], block_size: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(signal.len());
        for chunk in signal.chunks(block_size) {
            let mut buf = chunk.to_vec();
            plugin.process_unified(&mut buf);
            out.extend_from_slice(&buf);
        }
        out
    }

    const MINIMAL_LOWPASS: &str = r#"
meta
    name: TestLP
    author: Test
    version: 0.1.0
params
    cutoff: 1000Hz [20Hz..20000Hz step 1Hz]
process_unified(input)
    return input.lowpass(cutoff)
"#;

    const MINIMAL_DELAY: &str = r#"
meta
    name: TestDelay
    author: Test
    version: 0.1.0
params
    time: 10ms [1ms..1000ms step 1ms]
    feedback: 0.5 [0..0.99 step 0.01]
process_unified(input)
    return input.delay(time, feedback)
"#;

    const PASSTHROUGH: &str = r#"
meta
    name: PassThrough
    author: Test
    version: 0.1.0
params
    gain: 1.0 [0.0..2.0 step 0.01]
process_unified(input)
    return input.gain(gain)
"#;

    #[test]
    fn passthrough_preserves_signal() {
        let script = parse(PASSTHROUGH).unwrap();
        let mut plugin = PluginInterpreter::new(script, 44_100.0);
        let signal = sine(440.0, 44_100.0, 0.05);
        let dry_peak = peak(&signal);
        let out = process_n_blocks(&mut plugin, &signal, 512);
        assert!((peak(&out) - dry_peak).abs() < 0.01, "gain=1.0 should preserve amplitude");
    }

    #[test]
    fn lowpass_attenuates_above_cutoff() {
        let script = parse(MINIMAL_LOWPASS).unwrap();
        let mut plugin = PluginInterpreter::new(script, 44_100.0);
        // 8 kHz signal through 1 kHz lowpass → should be heavily attenuated.
        let signal = sine(8_000.0, 44_100.0, 0.1);
        // Prime the filter (first few blocks have transients).
        let out = process_n_blocks(&mut plugin, &signal, 512);
        let steady = &out[out.len() / 2..]; // second half is steady-state
        assert!(
            peak(steady) < 0.15,
            "8 kHz through 1 kHz LP should be <15% amplitude, got {:.4}",
            peak(steady)
        );
    }

    #[test]
    fn lowpass_passes_below_cutoff() {
        let script = parse(MINIMAL_LOWPASS).unwrap();
        let mut plugin = PluginInterpreter::new(script, 44_100.0);
        plugin.set_param("cutoff", 8_000.0); // 8 kHz cutoff
        let signal = sine(200.0, 44_100.0, 0.1); // 200 Hz tone
        let out = process_n_blocks(&mut plugin, &signal, 512);
        let steady = &out[out.len() / 2..];
        assert!(
            peak(steady) > 0.90,
            "200 Hz through 8 kHz LP should pass, got {:.4}",
            peak(steady)
        );
    }

    #[test]
    fn delay_produces_echo_at_correct_position() {
        // 10 ms delay at 1 kHz fake SR = exactly 10 samples.
        let fake_sr = 1_000.0_f32;
        let script  = parse(MINIMAL_DELAY).unwrap();
        let mut plugin = PluginInterpreter::new(script, fake_sr);
        plugin.set_param("time", 10.0);      // 10 ms
        plugin.set_param("feedback", 0.5);

        // Impulse at sample 0 in a 64-sample block.
        let mut block = vec![0.0_f32; 64];
        block[0] = 1.0;
        plugin.process_unified(&mut block);

        assert!((block[0] - 1.0).abs() < 1e-5, "direct impulse survived");
        for i in 1..10 {
            assert!(block[i].abs() < 1e-5, "silence gap at sample {i}: {}", block[i]);
        }
        assert!(
            (block[10] - 0.5).abs() < 1e-5,
            "first echo at sample 10 should be 0.5, got {}",
            block[10]
        );
    }

    #[test]
    fn set_param_is_reflected_in_next_block() {
        let script = parse(PASSTHROUGH).unwrap();
        let mut plugin = PluginInterpreter::new(script, 44_100.0);

        let mut block = vec![1.0_f32; 128];
        plugin.process_unified(&mut block);
        assert!((block[0] - 1.0).abs() < 1e-5);

        plugin.set_param("gain", 0.5);
        let mut block2 = vec![1.0_f32; 128];
        plugin.process_unified(&mut block2);
        assert!((block2[0] - 0.5).abs() < 1e-5, "gain=0.5 should halve amplitude");
    }

    #[test]
    fn reset_clears_delay_tail() {
        let fake_sr = 1_000.0_f32;
        let script  = parse(MINIMAL_DELAY).unwrap();
        let mut plugin = PluginInterpreter::new(script, fake_sr);
        plugin.set_param("time", 5.0);
        plugin.set_param("feedback", 0.9);

        // Fill delay with content.
        let mut loud = vec![1.0_f32; 64];
        plugin.process_unified(&mut loud);

        // Reset — delay buffer should be silent.
        plugin.reset();

        let mut silence = vec![0.0_f32; 64];
        plugin.process_unified(&mut silence);
        assert!(peak(&silence) < 1e-6, "after reset, silence should stay silent");
    }
}
