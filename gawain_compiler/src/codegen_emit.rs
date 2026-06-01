// Statement emission for codegen
use crate::ast::{Stmt, Expr, BinOp};
use crate::error::{GawainError, Result};
use std::fmt::Write;

/// Emit a sequence of DSL statements as Rust code.
///
/// `stream_outputs` controls what happens when a `return` statement is
/// encountered: each returned identifier is written back to the corresponding
/// `&mut SignalStream` parameter by name (e.g. `["stream"]` for mono,
/// `["left", "right"]` for stereo).
pub fn emit_stmts(
    out: &mut String,
    stmts: &[Stmt],
    state: &str,
    stream_outputs: &[&str],
    param_names: &[String],
) -> Result<()> {
    let mut delay_idx  = 0usize;
    let mut filter_idx = 0usize;

    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                let (rhs, di, fi) = emit_expr(value, state, delay_idx, filter_idx, param_names)?;
                delay_idx  = di;
                filter_idx = fi;
                writeln!(out, "        let {target} = {rhs};")
                    .map_err(|e| GawainError::Codegen(e.to_string()))?;
            }

            Stmt::Return(exprs) => {
                // Write each returned variable back into the corresponding output stream.
                for (i, expr) in exprs.iter().enumerate() {
                    if let Expr::Ident(ref var) = expr {
                        if let Some(&out_name) = stream_outputs.get(i) {
                            writeln!(out, "        *{out_name} = {var};")
                                .map_err(|e| GawainError::Codegen(e.to_string()))?;
                        }
                    }
                }
            }

            Stmt::Expr(e) => {
                let (rhs, di, fi) = emit_expr(e, state, delay_idx, filter_idx, param_names)?;
                delay_idx  = di;
                filter_idx = fi;
                writeln!(out, "        {rhs};")
                    .map_err(|e| GawainError::Codegen(e.to_string()))?;
            }
        }
    }
    Ok(())
}

pub fn emit_expr(
    expr: &Expr,
    state: &str,
    delay_idx: usize,
    filter_idx: usize,
    param_names: &[String],
) -> Result<(String, usize, usize)> {
    match expr {
        Expr::Literal(n) => Ok((format!("{n}_f32"), delay_idx, filter_idx)),

        // Only access via s.params if the identifier is a declared parameter;
        // local variables (stream bindings, let targets) are emitted as-is.
        Expr::Ident(name) => {
            if param_names.iter().any(|p| p == name) {
                Ok((format!("{state}.params.{name}"), delay_idx, filter_idx))
            } else {
                Ok((name.clone(), delay_idx, filter_idx))
            }
        }

        Expr::BinOp { op, left, right } => {
            let (l, di, fi) = emit_expr(left, state, delay_idx, filter_idx, param_names)?;
            let (r, di, fi) = emit_expr(right, state, di, fi, param_names)?;
            let op_str = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Pow => {
                    return Ok((format!("({l}).powf({r})"), di, fi));
                }
            };
            Ok((format!("({l} {op_str} {r})"), di, fi))
        }

        Expr::Neg(inner) => {
            let (code, di, fi) = emit_expr(inner, state, delay_idx, filter_idx, param_names)?;
            Ok((format!("(-{code})"), di, fi))
        }

        Expr::MethodCall { receiver, method, args } => {
            let (recv_code, mut di, mut fi) =
                emit_expr(receiver, state, delay_idx, filter_idx, param_names)?;

            // All method calls clone the receiver so variables can be reused
            // in subsequent operations or mix() arguments (value semantics).
            match method.as_str() {
                "delay" => {
                    let idx = di;
                    di     += 1;
                    let time_expr = args.get(0)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok(format!("{state}.params.time")))?;
                    let fb_expr = args.get(1)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok(format!("{state}.params.feedback")))?;

                    let code = format!(
                        "{{\n            let mut _tmp = ({recv_code}).clone();\n            \
                         {state}._delay_{idx}.set_delay(Duration::from_ms({time_expr}), {state}.sample_rate);\n            \
                         {state}._delay_{idx}.process(&mut _tmp, Percentage::new({fb_expr}));\n            \
                         _tmp\n        }}"
                    );
                    Ok((code, di, fi))
                }

                "lowpass" | "highpass" => {
                    let idx = fi;
                    fi     += 1;
                    let filter_type = if method == "lowpass" {
                        "FilterType::Lowpass"
                    } else {
                        "FilterType::Highpass"
                    };
                    let cutoff_expr = args.get(0)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok(format!("{state}.params.cutoff")))?;

                    let code = format!(
                        "{{\n            let mut _tmp = ({recv_code}).clone();\n            \
                         {state}._filter_{idx}.update({filter_type}, Frequency::new({cutoff_expr}), 0.7071, {state}.sample_rate);\n            \
                         {state}._filter_{idx}.process(&mut _tmp);\n            \
                         _tmp\n        }}"
                    );
                    Ok((code, di, fi))
                }

                "gain" => {
                    let gain_expr = args.get(0)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok("1.0_f32".to_owned()))?;
                    Ok((
                        format!("{{ let mut _tmp = ({recv_code}).clone(); _tmp.apply_gain({gain_expr}); _tmp }}"),
                        di, fi,
                    ))
                }

                "mix" => {
                    // mix(other, t): self * (1-t) + other * t, returned as new value.
                    let other_expr = args.get(0)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok("_dry".to_owned()))?;
                    let t_expr = args.get(1)
                        .map(|a| emit_expr(a, state, di, fi, param_names).map(|r| r.0))
                        .unwrap_or_else(|| Ok("0.5_f32".to_owned()))?;
                    Ok((
                        format!("{{ let mut _tmp = ({recv_code}).clone(); _tmp.lerp_mix(&({other_expr}), {t_expr}); _tmp }}"),
                        di, fi,
                    ))
                }

                other => {
                    Ok((format!("/* TODO: unhandled method '{other}' */ {recv_code}"), di, fi))
                }
            }
        }

        Expr::FuncCall { name, args: _ } => {
            Ok((format!("/* TODO: free function '{name}' */ 0.0_f32"), delay_idx, filter_idx))
        }
    }
}
