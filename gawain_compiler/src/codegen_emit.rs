// Statement emission for codegen
use std::collections::HashMap;
use crate::ast::{Stmt, Expr, BinOp};
use crate::error::{GawainError, Result};
use crate::registry;
use std::fmt::Write;

/// Emit a sequence of DSL statements as Rust code.
///
/// `stream_outputs` controls what happens when a `return` statement is
/// encountered: each returned identifier is written back to the corresponding
/// `&mut SignalStream` parameter by name (e.g. `["stream"]` for mono,
/// `["left", "right"]` for stereo).
pub fn emit_stmts(
    out:            &mut String,
    stmts:          &[Stmt],
    state:          &str,
    stream_outputs: &[&str],
    param_names:    &[String],
) -> Result<()> {
    let mut prim_counts: HashMap<&'static str, usize> = HashMap::new();

    for stmt in stmts {
        match stmt {
            Stmt::Assign { target, value } => {
                let rhs = emit_expr(value, state, &mut prim_counts, param_names)?;
                writeln!(out, "        let {target} = {rhs};")
                    .map_err(|e| GawainError::Codegen(e.to_string()))?;
            }

            Stmt::Return(exprs) => {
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
                let rhs = emit_expr(e, state, &mut prim_counts, param_names)?;
                writeln!(out, "        {rhs};")
                    .map_err(|e| GawainError::Codegen(e.to_string()))?;
            }
        }
    }
    Ok(())
}

pub fn emit_expr(
    expr:        &Expr,
    state:       &str,
    prim_counts: &mut HashMap<&'static str, usize>,
    param_names: &[String],
) -> Result<String> {
    match expr {
        Expr::Literal(n) => Ok(format!("{n}_f32")),

        Expr::Ident(name) => {
            if param_names.iter().any(|p| p == name) {
                Ok(format!("{state}.params.{name}"))
            } else {
                Ok(name.clone())
            }
        }

        Expr::BinOp { op, left, right } => {
            let l = emit_expr(left, state, prim_counts, param_names)?;
            let r = emit_expr(right, state, prim_counts, param_names)?;
            let op_str = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Pow => return Ok(format!("({l}).powf({r})")),
            };
            Ok(format!("({l} {op_str} {r})"))
        }

        Expr::Neg(inner) => {
            let code = emit_expr(inner, state, prim_counts, param_names)?;
            Ok(format!("(-{code})"))
        }

        Expr::MethodCall { receiver, method, args } => {
            let recv_code = emit_expr(receiver, state, prim_counts, param_names)?;

            match method.as_str() {
                // `mix` has a stream expression as its first arg, so it cannot
                // be pre-emitted as a scalar.  Keep it as a special case.
                "mix" => {
                    let other_expr = args.get(0)
                        .map(|a| emit_expr(a, state, prim_counts, param_names))
                        .unwrap_or_else(|| Ok("_dry".to_owned()))?;
                    let t_expr = args.get(1)
                        .map(|a| emit_expr(a, state, prim_counts, param_names))
                        .unwrap_or_else(|| Ok("0.5_f32".to_owned()))?;
                    Ok(format!(
                        "{{ let mut _tmp = ({recv_code}).clone(); _tmp.lerp_mix(&({other_expr}), {t_expr}); _tmp }}"
                    ))
                }

                other => {
                    if let Some(prim) = registry::lookup(other) {
                        // Consume the primitive's state slot index *before*
                        // emitting args so that nested calls get later indices
                        // (matches the traversal order in codegen_state.rs).
                        let idx = if prim.get_state_type(192_000).is_some() {
                            let c = prim_counts.entry(prim.name).or_insert(0);
                            let i = *c;
                            *c += 1;
                            i
                        } else {
                            0 // stateless — field name unused
                        };

                        let field = prim.field_name(idx);

                        // Pre-emit scalar args.
                        let arg_strs: Vec<String> = args.iter()
                            .map(|a| emit_expr(a, state, prim_counts, param_names))
                            .collect::<Result<_>>()?;
                        let arg_refs: Vec<&str> = arg_strs.iter().map(String::as_str).collect();

                        Ok((prim.emit)(&recv_code, &arg_refs, state, &field))
                    } else {
                        Ok(format!("/* TODO: unhandled method '{other}' */ {recv_code}"))
                    }
                }
            }
        }

        Expr::FuncCall { name, args: _ } => {
            Ok(format!("/* TODO: free function '{name}' */ 0.0_f32"))
        }
    }
}
