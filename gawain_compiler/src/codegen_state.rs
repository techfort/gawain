// State field analysis for codegen
use std::collections::HashMap;
use crate::ast::{Script, Stmt, Expr};
use crate::registry;
use super::CodegenConfig;

pub struct StateField {
    pub field_name: String,
    pub field_type: String,
    pub init_expr:  String,
    pub has_reset:  bool,
}

pub fn collect_state_fields(script: &Script, cfg: &CodegenConfig) -> Vec<StateField> {
    let mut fields  = Vec::new();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    let max_delay   = cfg.max_delay_samples;

    let all_stmts: Vec<&Stmt> = script
        .process_unified.iter().flat_map(|b| b.body.iter())
        .chain(script.process_stereo.iter().flat_map(|b| b.body.iter()))
        .collect();

    fn walk_expr(
        expr:      &Expr,
        fields:    &mut Vec<StateField>,
        counts:    &mut HashMap<&'static str, usize>,
        max_delay: usize,
    ) {
        if let Expr::MethodCall { receiver, method, args } = expr {
            if let Some(prim) = registry::lookup(method) {
                if let Some(type_str) = prim.get_state_type(max_delay) {
                    let idx   = counts.get(prim.name).copied().unwrap_or(0);
                    *counts.entry(prim.name).or_insert(0) += 1;
                    fields.push(StateField {
                        field_name: prim.field_name(idx),
                        field_type: type_str,
                        init_expr:  prim.init_expr.to_owned(),
                        has_reset:  prim.has_reset,
                    });
                }
            }
            walk_expr(receiver, fields, counts, max_delay);
            for a in args { walk_expr(a, fields, counts, max_delay); }
        }
    }

    for stmt in &all_stmts {
        match stmt {
            Stmt::Assign { value, .. } => walk_expr(value, &mut fields, &mut counts, max_delay),
            Stmt::Return(exprs)        => exprs.iter().for_each(|e| walk_expr(e, &mut fields, &mut counts, max_delay)),
            Stmt::Expr(e)              => walk_expr(e, &mut fields, &mut counts, max_delay),
        }
    }

    fields
}
