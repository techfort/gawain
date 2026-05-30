/// Parser for the `gui` block in Gawain-Script.
///
/// Re-uses the same `Spanned<Token>` stream produced by the shared lexer.
/// Called from the top-level `Parser::parse()` when it encounters the `gui`
/// keyword.
use crate::{
    error::{GawainError, Result},
    gui_ast::*,
    lexer::{Spanned, Token},
};

pub struct GuiParser<'src> {
    tokens: &'src [Spanned<'src>],
    pos:    usize,
}

impl<'src> GuiParser<'src> {
    pub fn new(tokens: &'src [Spanned<'src>], start_pos: usize) -> Self {
        Self { tokens, pos: start_pos }
    }

    /// Current read position so the outer parser can continue from here.
    pub fn pos(&self) -> usize { self.pos }

    /// Entry point: parse a full `gui` block (called after `gui` keyword is consumed).
    pub fn parse_gui(&mut self) -> Result<GuiDef> {
        self.expect_newline_then_indent()?;

        let mut theme  = Theme::Dark;
        let mut width  = 640u32;
        let mut height = 400u32;
        let mut layout: Option<LayoutNode> = None;

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }

            match self.current_token().clone() {
                Token::Ident("theme") => {
                    self.advance();
                    self.expect(Token::Colon)?;
                    let val = self.expect_ident()?;
                    theme = match val {
                        "dark"  => Theme::Dark,
                        "light" => Theme::Light,
                        other   => Theme::Custom(other.to_owned()),
                    };
                }
                Token::Ident("size") => {
                    self.advance();
                    self.expect(Token::Colon)?;
                    width  = self.expect_u32()?;
                    // Accept `640x400` or `640 x 400`.
                    if let Token::Ident(s) = self.current_token().clone() {
                        if s.starts_with('x') {
                            let rest: String = s.chars().skip(1).collect();
                            if let Ok(h) = rest.parse::<u32>() {
                                height = h;
                                self.advance();
                            } else {
                                self.advance();
                                height = self.expect_u32()?;
                            }
                        }
                    } else if self.current_is_ident("x") {
                        self.advance();
                        height = self.expect_u32()?;
                    }
                }
                Token::Ident("layout") => {
                    self.advance();
                    self.expect(Token::Colon)?;
                    layout = Some(self.parse_layout_root()?);
                }
                Token::Newline | Token::Indent | Token::Dedent => { self.advance(); }
                other => {
                    return Err(GawainError::Parse {
                        line: self.current_line(),
                        msg:  format!("unexpected token in gui block: {:?}", other),
                    });
                }
            }
        }

        if self.peek_token() == Some(&Token::Dedent) { self.advance(); }

        Ok(GuiDef {
            theme,
            size: (width, height),
            layout: layout.unwrap_or(LayoutNode::Stack { children: vec![] }),
        })
    }

    // ── Layout ────────────────────────────────────────────────────────────────

    fn parse_layout_root(&mut self) -> Result<LayoutNode> {
        let kind = self.expect_ident()?;
        match kind {
            "split" => {
                let dir = self.parse_direction_arg(Direction::Horizontal)?;
                self.expect_newline_then_indent()?;
                let children = self.parse_layout_children()?;
                Ok(LayoutNode::Split { direction: dir, children })
            }
            "grid" => {
                let (cols, rows) = self.parse_grid_args()?;
                self.expect_newline_then_indent()?;
                let children = self.parse_layout_children()?;
                Ok(LayoutNode::Grid { cols, rows, children })
            }
            "stack" => {
                self.expect_newline_then_indent()?;
                let children = self.parse_layout_children()?;
                Ok(LayoutNode::Stack { children })
            }
            _ => Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("unknown layout type '{kind}'"),
            }),
        }
    }

    fn parse_direction_arg(&mut self, default: Direction) -> Result<Direction> {
        if !self.current_is(Token::LParen) { return Ok(default); }
        self.advance();
        let dir_str = self.expect_ident()?;
        let dir = match dir_str {
            "horizontal" | "h" => Direction::Horizontal,
            "vertical"   | "v" => Direction::Vertical,
            _ => default,
        };
        if self.current_is(Token::RParen) { self.advance(); }
        Ok(dir)
    }

    fn parse_grid_args(&mut self) -> Result<(u32, u32)> {
        if !self.current_is(Token::LParen) { return Ok((2, 2)); }
        self.advance();
        let mut cols = 2u32;
        let mut rows = 2u32;
        // Accept: (cols=2, rows=2) or (2, 2)
        while !self.current_is(Token::RParen) && !self.at_eof() {
            if self.current_is_ident("cols") {
                self.advance();
                self.expect(Token::Eq)?;
                cols = self.expect_u32()?;
            } else if self.current_is_ident("rows") {
                self.advance();
                self.expect(Token::Eq)?;
                rows = self.expect_u32()?;
            } else if let Token::Number(n, _) = *self.current_token() {
                if cols == 2 { cols = n as u32; } else { rows = n as u32; }
                self.advance();
            }
            if self.current_is(Token::Comma) { self.advance(); }
        }
        if self.current_is(Token::RParen) { self.advance(); }
        Ok((cols, rows))
    }

    fn parse_layout_children(&mut self) -> Result<Vec<LayoutNode>> {
        let mut children = Vec::new();
        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }
            children.push(self.parse_node()?);
        }
        if self.current_is(Token::Dedent) { self.advance(); }
        Ok(children)
    }

    // ── Generic node dispatch ─────────────────────────────────────────────────

    fn parse_node(&mut self) -> Result<LayoutNode> {
        let kw = self.current_ident_str();
        match kw.as_deref() {
            Some("panel")             => self.parse_panel(),
            Some("section")           => self.parse_section(),
            Some("row")               => self.parse_row(),
            Some("stack")             => self.parse_stack_inline(),
            // Controls
            Some("knob")              => Ok(LayoutNode::Knob(self.parse_knob()?)),
            Some("slider")            => Ok(LayoutNode::Slider(self.parse_slider()?)),
            Some("toggle")            => Ok(LayoutNode::Toggle(self.parse_toggle()?)),
            Some("button")            => Ok(LayoutNode::Button(self.parse_button()?)),
            Some("xy_pad")            => Ok(LayoutNode::XYPad(self.parse_xy_pad()?)),
            Some("radio")             => Ok(LayoutNode::Radio(self.parse_radio()?)),
            // Displays
            Some("digit_display")     => Ok(LayoutNode::DigitDisplay(self.parse_digit_display()?)),
            Some("analog_gauge")      => Ok(LayoutNode::AnalogGauge(self.parse_analog_gauge()?)),
            Some("level_meter")       => Ok(LayoutNode::LevelMeter(self.parse_level_meter()?)),
            Some("envelope_display")  => Ok(LayoutNode::EnvelopeDisplay(self.parse_envelope_display()?)),
            // Visualisations
            Some("spectrum_analyser") => Ok(LayoutNode::SpectrumAnalyser(self.parse_spectrum_analyser()?)),
            Some("waveform")          => Ok(LayoutNode::Waveform(self.parse_waveform()?)),
            Some("oscilloscope")      => Ok(LayoutNode::Oscilloscope(self.parse_oscilloscope()?)),
            Some("phase_meter")       => Ok(LayoutNode::PhaseMeter(self.parse_phase_meter()?)),
            _ => Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("unknown GUI widget '{}'", kw.as_deref().unwrap_or("?")),
            }),
        }
    }

    // ── Structural parsers ────────────────────────────────────────────────────

    fn parse_panel(&mut self) -> Result<LayoutNode> {
        self.advance(); // consume 'panel'
        let title = self.try_parse_string_literal();
        self.expect_newline_then_indent()?;

        let mut props = PanelProps::default();
        let mut children = Vec::new();

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }

            if let Some(key) = self.current_ident_str() {
                match key.as_str() {
                    "width"      => { self.advance(); self.expect(Token::Colon)?; props.width      = Some(self.expect_u32()?); continue; }
                    "height"     => { self.advance(); self.expect(Token::Colon)?; props.height     = Some(self.expect_u32()?); continue; }
                    "padding"    => { self.advance(); self.expect(Token::Colon)?; props.padding    = Some(self.expect_u32()?); continue; }
                    "background" => { self.advance(); self.expect(Token::Colon)?; props.background = Some(self.consume_rest_of_line()); continue; }
                    _ => {}
                }
            }
            children.push(self.parse_node()?);
        }
        if self.current_is(Token::Dedent) { self.advance(); }
        Ok(LayoutNode::Panel { title, props, children })
    }

    fn parse_section(&mut self) -> Result<LayoutNode> {
        self.advance();
        let title        = self.try_parse_string_literal().unwrap_or_else(|| "Section".to_owned());
        let collapsible  = self.consume_flag("collapsible");
        self.expect_newline_then_indent()?;
        let children = self.parse_layout_children()?;
        Ok(LayoutNode::Section { title, collapsible, children })
    }

    fn parse_row(&mut self) -> Result<LayoutNode> {
        self.advance();
        self.expect_newline_then_indent()?;
        let children = self.parse_layout_children()?;
        Ok(LayoutNode::Row { children })
    }

    fn parse_stack_inline(&mut self) -> Result<LayoutNode> {
        self.advance();
        self.expect_newline_then_indent()?;
        let children = self.parse_layout_children()?;
        Ok(LayoutNode::Stack { children })
    }

    // ── Control parsers ───────────────────────────────────────────────────────

    fn parse_knob(&mut self) -> Result<KnobDef> {
        self.advance();
        let param = self.expect_ident()?.to_owned();
        let props = self.parse_props_block()?;

        Ok(KnobDef {
            param,
            label:        props.get("label").map(|s| strip_quotes(s)),
            size:         props.get("size").map(|s| match s.as_str() {
                              "small" => KnobSize::Small,
                              "large" => KnobSize::Large,
                              _       => KnobSize::Medium,
                          }).unwrap_or_default(),
            color:        props.get("color").cloned(),
            curve:        props.get("curve").map(|s| parse_curve(s)).unwrap_or_default(),
            stepped:      props.get("stepped").and_then(|s| s.parse().ok()),
            show_value:   props.get("show_value").map_or(true, |v| v != "false"),
            unit_display: props.get("unit").cloned(),
        })
    }

    fn parse_slider(&mut self) -> Result<SliderDef> {
        self.advance();
        let param = self.expect_ident()?.to_owned();
        let props = self.parse_props_block()?;

        Ok(SliderDef {
            param,
            label:       props.get("label").map(|s| strip_quotes(s)),
            orientation: props.get("orientation").map(|s| match s.as_str() {
                             "horizontal" => Orientation::Horizontal,
                             _            => Orientation::Vertical,
                         }).unwrap_or_default(),
            color:       props.get("color").cloned(),
            curve:       props.get("curve").map(|s| parse_curve(s)).unwrap_or_default(),
            show_value:  props.get("show_value").map_or(true, |v| v != "false"),
            length:      props.get("length").and_then(|s| s.parse().ok()),
        })
    }

    fn parse_toggle(&mut self) -> Result<ToggleDef> {
        self.advance();
        let param = self.expect_ident()?.to_owned();
        let props = self.parse_props_block()?;

        Ok(ToggleDef {
            param,
            label: props.get("label").map(|s| strip_quotes(s)),
            color: props.get("color").cloned(),
            style: props.get("style").map(|s| match s.as_str() {
                       "button" => ToggleStyle::Button,
                       "led"    => ToggleStyle::Led,
                       _        => ToggleStyle::Switch,
                   }).unwrap_or_default(),
        })
    }

    fn parse_button(&mut self) -> Result<ButtonDef> {
        self.advance();
        let param = if matches!(self.current_token(), Token::Ident(_)) {
            let s = self.expect_ident()?.to_owned();
            Some(s)
        } else { None };
        let props = self.parse_props_block()?;

        Ok(ButtonDef {
            param,
            label:  props.get("label").map(|s| strip_quotes(s)).unwrap_or_default(),
            color:  props.get("color").cloned(),
            action: props.get("action").map(|s| match s.as_str() {
                        "reset" => ButtonAction::Reset,
                        "load"  => ButtonAction::Load,
                        "save"  => ButtonAction::Save,
                        _       => ButtonAction::Trigger,
                    }).unwrap_or(ButtonAction::Trigger),
        })
    }

    fn parse_xy_pad(&mut self) -> Result<XYPadDef> {
        self.advance();
        let props = self.parse_props_block()?;

        Ok(XYPadDef {
            param_x: props.get("x").cloned().unwrap_or_else(|| "x".to_owned()),
            param_y: props.get("y").cloned().unwrap_or_else(|| "y".to_owned()),
            label_x: props.get("label_x").map(|s| strip_quotes(s)),
            label_y: props.get("label_y").map(|s| strip_quotes(s)),
            color:   props.get("color").cloned(),
            size:    props.get("size").and_then(|s| s.parse().ok()),
        })
    }

    fn parse_radio(&mut self) -> Result<RadioDef> {
        self.advance();
        let param = self.expect_ident()?.to_owned();
        let props = self.parse_props_block()?;

        let options: Vec<String> = props.get("options")
            .map(|s| s.split(',').map(|o| o.trim().to_owned()).collect())
            .unwrap_or_default();

        Ok(RadioDef {
            param,
            label:   props.get("label").map(|s| strip_quotes(s)),
            options,
            style:   props.get("style").map(|s| match s.as_str() {
                         "tabs"    => RadioStyle::Tabs,
                         "buttons" => RadioStyle::Buttons,
                         _         => RadioStyle::Segmented,
                     }).unwrap_or_default(),
        })
    }

    // ── Display parsers ───────────────────────────────────────────────────────

    fn parse_digit_display(&mut self) -> Result<DigitDisplayDef> {
        self.advance();
        let param = if matches!(self.current_token(), Token::Ident(_)) {
            let s = self.expect_ident()?.to_owned();
            Some(s)
        } else { None };
        let props = self.parse_props_block()?;

        Ok(DigitDisplayDef {
            param,
            label:   props.get("label").map(|s| strip_quotes(s)),
            digits:  props.get("digits").and_then(|s| s.parse().ok()).unwrap_or(4),
            decimal: props.get("decimal").and_then(|s| s.parse().ok()).unwrap_or(1),
            style:   props.get("style").map(|s| match s.as_str() {
                         "lcd"   => DigitStyle::Lcd,
                         "plain" => DigitStyle::Plain,
                         _       => DigitStyle::Led,
                     }).unwrap_or_default(),
            unit:    props.get("unit").cloned(),
        })
    }

    fn parse_analog_gauge(&mut self) -> Result<AnalogGaugeDef> {
        self.advance();
        let param = if matches!(self.current_token(), Token::Ident(_)) {
            Some(self.expect_ident()?.to_owned())
        } else { None };
        let props = self.parse_props_block()?;

        Ok(AnalogGaugeDef {
            param,
            label:    props.get("label").map(|s| strip_quotes(s)),
            style:    props.get("style").map(|s| match s.as_str() {
                          "needle" => GaugeStyle::Needle,
                          "bar"    => GaugeStyle::Bar,
                          _        => GaugeStyle::Arc,
                      }).unwrap_or_default(),
            segments: props.get("segments").and_then(|s| s.parse().ok()).unwrap_or(10),
            color:    props.get("color").cloned(),
            size:     props.get("size").and_then(|s| s.parse().ok()),
        })
    }

    fn parse_level_meter(&mut self) -> Result<LevelMeterDef> {
        self.advance();
        let props = self.parse_props_block()?;

        Ok(LevelMeterDef {
            channels:  props.get("channels").and_then(|s| s.parse().ok()).unwrap_or(2),
            peak_hold: props.get("peak_hold").map_or(true, |v| v != "false"),
            decay_ms:  props.get("decay_ms").and_then(|s| s.parse().ok()).unwrap_or(2000),
            rms:       props.get("rms").map_or(false, |v| v == "true"),
            width:     props.get("width").and_then(|s| s.parse().ok()),
            height:    props.get("height").and_then(|s| s.parse().ok()),
        })
    }

    fn parse_envelope_display(&mut self) -> Result<EnvelopeDisplayDef> {
        self.advance();
        let props = self.parse_props_block()?;
        Ok(EnvelopeDisplayDef {
            param_attack:  props.get("attack").cloned(),
            param_decay:   props.get("decay").cloned(),
            param_sustain: props.get("sustain").cloned(),
            param_release: props.get("release").cloned(),
            color:         props.get("color").cloned(),
            height:        props.get("height").and_then(|s| s.parse().ok()),
        })
    }

    // ── Visualisation parsers ─────────────────────────────────────────────────

    fn parse_spectrum_analyser(&mut self) -> Result<SpectrumAnalyserDef> {
        self.advance();
        let props = self.parse_props_block()?;
        let mut def = SpectrumAnalyserDef::default();

        if let Some(h)  = props.get("height")       { def.height    = h.parse().ok(); }
        if let Some(n)  = props.get("fft_size")      { def.fft_size  = n.parse().unwrap_or(2048); }
        if let Some(v)  = props.get("min_db")        { def.min_db    = v.parse().unwrap_or(-90.0); }
        if let Some(v)  = props.get("max_db")        { def.max_db    = v.parse().unwrap_or(0.0); }
        if let Some(v)  = props.get("smoothing")     { def.smoothing = v.parse().unwrap_or(0.75); }
        if let Some(v)  = props.get("fill")          { def.fill      = v != "false"; }
        if let Some(v)  = props.get("show_peaks")    { def.show_peaks = v != "false"; }
        if let Some(v)  = props.get("show_grid")     { def.show_grid  = v != "false"; }
        if let Some(cs) = props.get("color_scheme")  { def.color_scheme = parse_color_scheme(cs); }

        Ok(def)
    }

    fn parse_waveform(&mut self) -> Result<WaveformDef> {
        self.advance();
        let props = self.parse_props_block()?;
        let mut def = WaveformDef::default();

        if let Some(h)  = props.get("height")   { def.height   = h.parse().ok(); }
        if let Some(d)  = props.get("duration")  {
            def.duration = d.trim_end_matches("ms").parse().unwrap_or(50.0);
        }
        if let Some(c)  = props.get("color")    { def.color    = Some(c.clone()); }
        if let Some(f)  = props.get("fill")     { def.fill     = f != "false"; }
        if let Some(t)  = props.get("trigger")  {
            def.trigger = match t.as_str() {
                "rising_edge"  | "rising"  => WaveformTrigger::RisingEdge,
                "falling_edge" | "falling" => WaveformTrigger::FallingEdge,
                _                          => WaveformTrigger::Free,
            };
        }
        Ok(def)
    }

    fn parse_oscilloscope(&mut self) -> Result<OscilloscopeDef> {
        self.advance();
        let props = self.parse_props_block()?;
        Ok(OscilloscopeDef {
            height:   props.get("height").and_then(|s| s.parse().ok()),
            time_div: props.get("time_div").and_then(|s| s.parse().ok()).unwrap_or(1.0),
            volt_div: props.get("volt_div").and_then(|s| s.parse().ok()).unwrap_or(0.5),
            color:    props.get("color").cloned(),
            channels: props.get("channels").and_then(|s| s.parse().ok()).unwrap_or(2),
        })
    }

    fn parse_phase_meter(&mut self) -> Result<PhaseMeterDef> {
        self.advance();
        let props = self.parse_props_block()?;
        Ok(PhaseMeterDef {
            size:  props.get("size").and_then(|s| s.parse().ok()),
            color: props.get("color").cloned(),
        })
    }

    // ── Props block: key: value pairs inside an indented block ────────────────

    fn parse_props_block(&mut self) -> Result<std::collections::HashMap<String, String>> {
        let mut map = std::collections::HashMap::new();
        self.skip_trailing_tokens_on_line(); // skip any same-line tokens

        if !self.current_is(Token::Newline) { return Ok(map); }
        self.advance(); // consume newline

        if !self.current_is(Token::Indent) { return Ok(map); }
        self.advance(); // consume indent

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }

            // If we encounter a structural keyword, stop (not a property).
            if let Some(kw) = self.current_ident_str() {
                let is_widget = matches!(
                    kw.as_str(),
                    "knob" | "slider" | "toggle" | "button" | "xy_pad" | "radio"
                    | "digit_display" | "analog_gauge" | "level_meter" | "envelope_display"
                    | "spectrum_analyser" | "waveform" | "oscilloscope" | "phase_meter"
                    | "panel" | "section" | "row" | "stack"
                );
                if is_widget { break; }
            }

            let key = match self.current_token() {
                Token::Ident(s) => { let k = s.to_string(); self.advance(); k }
                _ => break,
            };

            if !self.current_is(Token::Colon) { break; }
            self.advance();

            let value = self.consume_rest_of_line();
            map.insert(key, value);
        }

        if self.current_is(Token::Dedent) { self.advance(); }
        Ok(map)
    }

    // ── Token utilities ───────────────────────────────────────────────────────

    fn current_token(&self) -> &Token<'src> {
        self.tokens.get(self.pos).map(|s| &s.token).unwrap_or(&Token::Eof)
    }

    fn peek_token(&self) -> Option<&Token<'src>> {
        self.tokens.get(self.pos + 1).map(|s| &s.token)
    }

    fn current_line(&self) -> usize {
        self.tokens.get(self.pos).map(|s| s.line).unwrap_or(0)
    }

    fn at_eof(&self) -> bool { matches!(self.current_token(), Token::Eof) }

    fn at_dedent_or_eof(&self) -> bool {
        matches!(self.current_token(), Token::Dedent | Token::Eof)
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() { self.pos += 1; }
    }

    fn current_is(&self, tok: Token) -> bool { *self.current_token() == tok }

    fn current_is_ident(&self, name: &str) -> bool {
        matches!(self.current_token(), Token::Ident(s) if *s == name)
    }

    fn current_ident_str(&self) -> Option<String> {
        if let Token::Ident(s) = self.current_token() { Some(s.to_string()) } else { None }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current_token(), Token::Newline) { self.advance(); }
    }

    fn skip_trailing_tokens_on_line(&mut self) {
        while !matches!(self.current_token(), Token::Newline | Token::Eof) {
            self.advance();
        }
    }

    fn expect(&mut self, tok: Token<'src>) -> Result<()> {
        if *self.current_token() == tok { self.advance(); Ok(()) }
        else {
            Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected {:?}, got {:?}", tok, self.current_token()),
            })
        }
    }

    fn expect_newline(&mut self) -> Result<()> {
        match self.current_token() {
            Token::Newline | Token::Eof => { self.advance(); Ok(()) }
            other => Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected newline, got {:?}", other),
            }),
        }
    }

    /// Expect a newline, skip any subsequent blank lines, then expect an Indent.
    /// This tolerates blank lines between a block header and its body.
    fn expect_newline_then_indent(&mut self) -> Result<()> {
        self.expect_newline()?;
        self.skip_newlines();
        self.expect(Token::Indent)
    }

    fn expect_ident(&mut self) -> Result<&'src str> {
        if let Token::Ident(s) = self.current_token() {
            let s = *s;
            self.advance();
            Ok(s)
        } else {
            Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected identifier, got {:?}", self.current_token()),
            })
        }
    }

    fn expect_u32(&mut self) -> Result<u32> {
        if let Token::Number(n, _) = *self.current_token() {
            self.advance();
            Ok(n as u32)
        } else {
            Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected number, got {:?}", self.current_token()),
            })
        }
    }

    fn try_parse_string_literal(&mut self) -> Option<String> {
        // Accept a bare identifier run as a title, or a quoted Str token.
        match self.current_token() {
            Token::Str(s) => { let s = s.to_string(); self.advance(); Some(s) }
            Token::Ident(s) => {
                // Collect adjacent idents as a title (e.g. `panel Delay Controls`)
                let mut parts = vec![s.to_string()];
                self.advance();
                while let Token::Ident(s2) = self.current_token() {
                    parts.push(s2.to_string());
                    self.advance();
                }
                Some(parts.join(" "))
            }
            _ => None,
        }
    }

    fn consume_flag(&mut self, name: &str) -> bool {
        if self.current_is_ident(name) { self.advance(); true } else { false }
    }

    /// Read all tokens until the next newline as a joined string.
    fn consume_rest_of_line(&mut self) -> String {
        let mut parts = Vec::new();
        loop {
            match self.current_token() {
                Token::Newline | Token::Eof => break,
                Token::Ident(s)   => { parts.push(s.to_string()); self.advance(); }
                Token::Number(_, orig) => {
                    let o = orig.to_string();
                    if !parts.is_empty() && !o.starts_with('.') { parts.push(" ".into()); }
                    parts.push(o);
                    self.advance();
                }
                Token::Dot   => { parts.push(".".into()); self.advance(); }
                Token::Minus => { parts.push("-".into()); self.advance(); }
                Token::Colon => { parts.push(":".into()); self.advance(); }
                Token::Comma => { parts.push(",".into()); self.advance(); }
                _            => { self.advance(); }
            }
        }
        parts.concat().trim().to_owned()
    }
}

// ── Free functions ─────────────────────────────────────────────────────────────

fn strip_quotes(s: &str) -> String {
    s.trim_matches('"').trim_matches('\'').to_owned()
}

fn parse_curve(s: &str) -> Curve {
    match s.trim() {
        "logarithmic" | "log" => Curve::Logarithmic,
        "exponential" | "exp" => Curve::Exponential(2.0),
        "sqrt"                => Curve::SquareRoot,
        _                     => Curve::Linear,
    }
}

fn parse_color_scheme(s: &str) -> ColorScheme {
    match s.trim() {
        "fire" | "Fire" => ColorScheme::Fire,
        "ice"  | "Ice"  => ColorScheme::Ice,
        "neon" | "Neon" => ColorScheme::Neon,
        _ if s.contains(',') => {
            let mut parts = s.splitn(2, ',');
            let a = parts.next().unwrap_or("").trim().to_owned();
            let b = parts.next().unwrap_or("").trim().to_owned();
            ColorScheme::Gradient(a, b)
        }
        other => ColorScheme::Solid(other.to_owned()),
    }
}
