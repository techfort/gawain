// State field analysis for codegen
use crate::ast::{Script, Stmt, Expr};
use super::CodegenConfig;

pub struct StateField {
    pub field_name:  String,
    pub field_type:  String,
    pub init_expr:   String,
    pub update_expr: Option<String>,
    pub reset_expr:  Option<String>,
}

pub fn collect_state_fields(script: &Script, cfg: &CodegenConfig) -> Vec<StateField> {
    let mut fields = Vec::new();
    let mut delay_count  = 0usize;
    let mut filter_count = 0usize;

    let all_stmts: Vec<&Stmt> = script
        .process_unified
        .iter()
        .flat_map(|b| b.body.iter())
        .chain(script.process_stereo.iter().flat_map(|b| b.body.iter()))
        .collect();

    fn walk_expr(
        expr: &Expr,
        fields: &mut Vec<StateField>,
        delay_count: &mut usize,
        filter_count: &mut usize,
        cfg: &CodegenConfig,
    ) {
        if let Expr::MethodCall { method, .. } = expr {
            match method.as_str() {
                "delay" => {
                    let idx = *delay_count;
                    *delay_count += 1;
                    let max = cfg.max_delay_samples;
                    fields.push(StateField {
                        field_name:  format!("_delay_{}", idx),
                        field_type:  format!("DelayLine<{}>", max),
                        init_expr:   format!("DelayLine::new()"),
                        update_expr: None,
                        reset_expr:  Some(format!("self.state._delay_{}.reset()", idx)),
                    });
                }
                "lowpass" | "highpass" => {
                    let idx = *filter_count;
                    *filter_count += 1;
                    fields.push(StateField {
                        field_name:  format!("_filter_{}", idx),
                        field_type:  String::from("BiquadFilter"),
                        init_expr:   String::from("BiquadFilter::identity()"),
                        update_expr: None,
                        reset_expr:  Some(format!("self.state._filter_{}.reset()", idx)),
                    });
                }
                _ => {}
            }
        }
        // Recurse into receiver.
        if let Expr::MethodCall { receiver, args, .. } = expr {
            walk_expr(receiver, fields, delay_count, filter_count, cfg);
            for a in args {
                walk_expr(a, fields, delay_count, filter_count, cfg);
            }
        }
    }

    for stmt in &all_stmts {
        match stmt {
            Stmt::Assign { value, .. } => {
                walk_expr(value, &mut fields, &mut delay_count, &mut filter_count, cfg);
            }
            Stmt::Return(exprs) => {
                for e in exprs {
                    walk_expr(e, &mut fields, &mut delay_count, &mut filter_count, cfg);
                }
            }
            Stmt::Expr(e) => {
                walk_expr(e, &mut fields, &mut delay_count, &mut filter_count, cfg);
            }
        }
    }

    fields
}
