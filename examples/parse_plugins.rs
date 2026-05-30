/// Parse every plugin in `examples/plugins/` and print a summary of each.
///
/// Run with:
///   cargo run -p gawain_compiler --example parse_plugins
use gawain_compiler::{codegen::CodegenConfig, generate, parse};
use std::{fs, path::Path, time::Instant};

fn main() {
    let plugins_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()          // gawain_compiler → workspace root
        .unwrap()
        .join("examples/plugins");

    let mut entries: Vec<_> = fs::read_dir(&plugins_dir)
        .expect("examples/plugins/ not found")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("gawain"))
        .collect();

    entries.sort_by_key(|e| e.file_name());

    let separator = "─".repeat(72);
    println!("\n  Gawain Plugin Gallery\n  {separator}\n");

    for entry in &entries {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy();
        let src  = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));

        let t0     = Instant::now();
        let script = match parse(&src) {
            Ok(s)  => s,
            Err(e) => {
                eprintln!("  ✗  {name}: PARSE ERROR — {e}");
                continue;
            }
        };
        let parse_ms = t0.elapsed().as_micros();

        // Codegen.
        let cfg  = CodegenConfig::default();
        let code = match generate(&script, &cfg) {
            Ok(c)  => c,
            Err(e) => {
                eprintln!("  ✗  {name}: CODEGEN ERROR — {e}");
                continue;
            }
        };
        let total_ms = t0.elapsed().as_micros();

        // ── Summary ──────────────────────────────────────────────────────
        let meta   = &script.meta;
        let params = &script.params;
        let has_u  = script.process_unified.is_some();
        let has_s  = script.process_stereo.is_some();
        let has_g  = script.gui.is_some();

        println!("  ● {}", meta.name);
        println!("    Author  : {}", meta.author);
        println!("    Version : {}", meta.version);
        println!("    Source  : {name}");
        println!();

        // Parameter table.
        println!("    Parameters ({}):", params.len());
        for p in params {
            let unit_str = p.unit.as_str();
            let unit_disp = if unit_str.is_empty() { String::new() } else { format!(" {unit_str}") };
            let stepped = p.step.as_ref().map(|s| format!(", step {}{unit_disp}", s.number))
                                         .unwrap_or_default();
            println!(
                "      {:16} {:>8}{unit_disp}   [{}{unit_disp} .. {}{unit_disp}{}]",
                p.name,
                p.default.number,
                p.min.number,
                p.max.number,
                stepped,
            );
        }
        println!();

        // Process blocks.
        println!("    Process blocks:");
        if has_u {
            let block = script.process_unified.as_ref().unwrap();
            println!(
                "      process_unified({})  —  {} statement{}",
                block.input_name,
                block.body.len(),
                if block.body.len() == 1 { "" } else { "s" },
            );
        }
        if has_s {
            let block = script.process_stereo.as_ref().unwrap();
            println!(
                "      process_stereo({}, {})  —  {} statement{}",
                block.input_l,
                block.input_r,
                block.body.len(),
                if block.body.len() == 1 { "" } else { "s" },
            );
        }
        println!();

        // GUI block.
        if has_g {
            let gui = script.gui.as_ref().unwrap();
            let theme_name = match &gui.theme {
                gawain_compiler::gui_ast::Theme::Dark         => "dark",
                gawain_compiler::gui_ast::Theme::Light        => "light",
                gawain_compiler::gui_ast::Theme::Custom(path) => path.as_str(),
            };
            println!(
                "    GUI: {}×{} px, theme: {}",
                gui.size.0, gui.size.1, theme_name,
            );
            println!("      {}", layout_summary(&gui.layout));
        } else {
            println!("    GUI: (none — headless plugin)");
        }
        println!();

        // Codegen stats.
        let lines = code.lines().count();
        println!(
            "    Codegen: {lines} lines of Rust  (parse {parse_ms} µs, total {total_ms} µs)",
        );
        println!("  {separator}\n");
    }

    println!("  {} plugin{} processed.\n", entries.len(), if entries.len() == 1 { "" } else { "s" });
}

// ── Layout summary printer ────────────────────────────────────────────────────

fn layout_summary(node: &gawain_compiler::gui_ast::LayoutNode) -> String {
    use gawain_compiler::gui_ast::LayoutNode;
    match node {
        LayoutNode::Split { direction, children } => {
            let dir = match direction {
                gawain_compiler::gui_ast::Direction::Horizontal => "horizontal",
                gawain_compiler::gui_ast::Direction::Vertical   => "vertical",
            };
            let child_summaries: Vec<_> = children.iter().map(layout_summary).collect();
            format!("split({dir}: {})", child_summaries.join(" | "))
        }
        LayoutNode::Panel { title, children, .. } => {
            let t = title.as_deref().unwrap_or("panel");
            let widget_count = count_widgets(children);
            format!("panel \"{t}\" ({widget_count} widgets)")
        }
        LayoutNode::Section { title, children, .. } => {
            format!("section \"{title}\" ({})", count_widgets(children))
        }
        LayoutNode::Knob(k)          => format!("knob:{}",      k.param),
        LayoutNode::Slider(s)        => format!("slider:{}",    s.param),
        LayoutNode::Toggle(t)        => format!("toggle:{}",    t.param),
        LayoutNode::XYPad(p)         => format!("xy_pad:{}/{}", p.param_x, p.param_y),
        LayoutNode::Radio(r)         => format!("radio:{}",     r.param),
        LayoutNode::SpectrumAnalyser(_) => "spectrum_analyser".to_owned(),
        LayoutNode::Waveform(_)      => "waveform".to_owned(),
        LayoutNode::LevelMeter(_)    => "level_meter".to_owned(),
        LayoutNode::AnalogGauge(g)   => format!("gauge:{}", g.param.as_deref().unwrap_or("?")),
        LayoutNode::DigitDisplay(d)  => format!("digit:{}", d.param.as_deref().unwrap_or("?")),
        LayoutNode::Oscilloscope(_)  => "oscilloscope".to_owned(),
        LayoutNode::PhaseMeter(_)    => "phase_meter".to_owned(),
        LayoutNode::Row { children } | LayoutNode::Stack { children } => {
            format!("row({})", children.iter().map(layout_summary).collect::<Vec<_>>().join(", "))
        }
        _ => "node".to_owned(),
    }
}

fn count_widgets(nodes: &[gawain_compiler::gui_ast::LayoutNode]) -> usize {
    use gawain_compiler::gui_ast::LayoutNode;
    nodes.iter().map(|n| match n {
        LayoutNode::Panel { children, .. }
        | LayoutNode::Section { children, .. }
        | LayoutNode::Row { children }
        | LayoutNode::Stack { children }
        | LayoutNode::Split { children, .. } => count_widgets(children),
        _ => 1,
    }).sum()
}
