/// Token-stream parser for Gawain-Script.
///
/// Consumes a `&[Spanned]` produced by the lexer and constructs an [`ast::Script`].
/// All string data borrows from the original source lifetime.
use crate::{
    ast::*,
    error::{GawainError, Result},
    gui_parser::GuiParser,
    lexer::{Spanned, Token},
};

pub struct Parser<'src> {
    tokens: &'src [Spanned<'src>],
    pos:    usize,
}

impl<'src> Parser<'src> {
    pub fn new(tokens: &'src [Spanned<'src>]) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse(mut self) -> Result<Script> {
        let mut meta     = MetaBlock::default();
        let mut params   = Vec::new();
        let mut unified  = None;
        let mut stereo   = None;
        let mut gui      = None;

        self.skip_newlines();

        while !self.at_eof() {
            match self.current_token() {
                Token::Meta => {
                    self.advance();
                    meta = self.parse_meta_block()?;
                }
                Token::Params => {
                    self.advance();
                    params = self.parse_params_block()?;
                }
                Token::ProcessUnified => {
                    self.advance();
                    unified = Some(self.parse_process_unified()?);
                }
                Token::ProcessStereo => {
                    self.advance();
                    stereo = Some(self.parse_process_stereo()?);
                }
                Token::Ident("gui") => {
                    self.advance();
                    let mut gp = GuiParser::new(self.tokens, self.pos);
                    let gui_def = gp.parse_gui()?;
                    self.pos = gp.pos();
                    gui = Some(gui_def);
                }
                Token::Newline | Token::Dedent | Token::Indent => {
                    self.advance();
                }
                other => {
                    return Err(GawainError::Parse {
                        line: self.current_line(),
                        msg:  format!("unexpected token {:?} at top level", other),
                    });
                }
            }
        }

        Ok(Script { meta, params, process_unified: unified, process_stereo: stereo, gui })
    }

    // ── Meta block ────────────────────────────────────────────────────────

    fn parse_meta_block(&mut self) -> Result<MetaBlock> {
        self.expect_newline()?;
        self.expect(Token::Indent)?;

        let mut name    = String::from("Unnamed");
        let mut author  = String::from("Unknown");
        let mut version = String::from("0.1.0");

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }

            let key = self.expect_ident()?;
            self.expect(Token::Colon)?;
            let value = self.parse_rest_of_line_as_string();

            match key {
                "name"    => name    = value,
                "author"  => author  = value,
                "version" => version = value,
                _         => {} // ignore unknown meta keys
            }
        }

        if self.peek_token() == Some(&Token::Dedent) { self.advance(); }
        Ok(MetaBlock { name, author, version })
    }

    // ── Params block ──────────────────────────────────────────────────────

    fn parse_params_block(&mut self) -> Result<Vec<ParamDef>> {
        self.expect_newline()?;
        self.expect(Token::Indent)?;

        let mut params = Vec::new();

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }
            params.push(self.parse_param_def()?);
        }

        if self.peek_token() == Some(&Token::Dedent) { self.advance(); }
        Ok(params)
    }

    fn parse_param_def(&mut self) -> Result<ParamDef> {
        let name = self.expect_ident()?.to_owned();
        self.expect(Token::Colon)?;

        let default = self.parse_param_value()?;
        let unit    = default.unit;

        // Optional range: `[min..max step s]`
        let (min, max, step) = if self.current_is(Token::LBracket) {
            self.advance();
            let min  = self.parse_param_value()?;
            self.expect(Token::DotDot)?;
            let max  = self.parse_param_value()?;
            let step = if self.current_is_ident("step") {
                self.advance();
                Some(self.parse_param_value()?)
            } else {
                None
            };
            self.expect(Token::RBracket)?;
            (min, max, step)
        } else {
            let min = ParamValue { number: 0.0, unit };
            let max = ParamValue { number: 1.0, unit };
            (min, max, None)
        };

        Ok(ParamDef { name, default, min, max, step, unit })
    }

    fn parse_param_value(&mut self) -> Result<ParamValue> {
        // Handle optional sign prefix: -40  or  +6
        let neg = self.current_is(Token::Minus);
        let pos = self.current_is(Token::Plus);
        if neg || pos { self.advance(); }
        let mut number = self.expect_number()?;
        if neg { number = -number; }
        let unit = self.consume_unit_token();
        Ok(ParamValue { number, unit })
    }

    fn consume_unit_token(&mut self) -> AudioUnit {
        match self.current_token() {
            Token::UnitHz      => { self.advance(); AudioUnit::Hz }
            Token::UnitMs      => { self.advance(); AudioUnit::Ms }
            Token::UnitSeconds => { self.advance(); AudioUnit::Seconds }
            Token::UnitPercent => { self.advance(); AudioUnit::Percent }
            Token::UnitDb      => { self.advance(); AudioUnit::Db }
            _                  => AudioUnit::None,
        }
    }

    // ── Process blocks ────────────────────────────────────────────────────

    fn parse_process_unified(&mut self) -> Result<ProcessBlock> {
        self.expect(Token::LParen)?;
        let input_name = self.expect_ident()?.to_owned();
        self.expect(Token::RParen)?;
        let body = self.parse_block()?;
        Ok(ProcessBlock { input_name, body })
    }

    fn parse_process_stereo(&mut self) -> Result<StereoBlock> {
        self.expect(Token::LParen)?;
        let input_l = self.expect_ident()?.to_owned();
        self.expect(Token::Comma)?;
        let input_r = self.expect_ident()?.to_owned();
        self.expect(Token::RParen)?;
        let body = self.parse_block()?;
        Ok(StereoBlock { input_l, input_r, body })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>> {
        self.expect_newline()?;
        self.skip_newlines(); // tolerate blank lines between header and body
        self.expect(Token::Indent)?;

        let mut stmts = Vec::new();

        loop {
            self.skip_newlines();
            if self.at_dedent_or_eof() { break; }
            stmts.push(self.parse_stmt()?);
        }

        if self.peek_token() == Some(&Token::Dedent) { self.advance(); }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        if self.current_is(Token::Return) {
            self.advance();
            let mut exprs = vec![self.parse_expr()?];
            while self.current_is(Token::Comma) {
                self.advance();
                exprs.push(self.parse_expr()?);
            }
            return Ok(Stmt::Return(exprs));
        }

        // Try to parse `ident = expr` (assignment).
        if let Token::Ident(name) = self.current_token().clone() {
            if self.peek_is(Token::Eq) {
                let name = name.to_owned();
                self.advance(); // consume ident
                self.advance(); // consume =
                let value = self.parse_expr()?;
                return Ok(Stmt::Assign { target: name, value });
            }
        }

        // Otherwise it's a bare expression statement.
        Ok(Stmt::Expr(self.parse_expr()?))
    }

    // ── Expression parser (precedence climbing) ───────────────────────────

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_add()
    }

    fn parse_add(&mut self) -> Result<Expr> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.current_token() {
                Token::Plus  => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _            => break,
            };
            self.advance();
            let right = self.parse_mul()?;
            left = Expr::BinOp { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.current_token() {
                Token::Star     => BinOp::Mul,
                Token::Slash    => BinOp::Div,
                Token::StarStar => BinOp::Pow,
                _               => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::BinOp { op, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        if self.current_is(Token::Minus) {
            self.advance();
            return Ok(Expr::Neg(Box::new(self.parse_postfix()?)));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr> {
        let mut expr = self.parse_primary()?;
        // Chain of `.method(args)` calls.
        while self.current_is(Token::Dot) {
            self.advance();
            let method = self.expect_ident()?.to_owned();
            let args = if self.current_is(Token::LParen) {
                self.advance();
                self.parse_arg_list()?
            } else {
                Vec::new()
            };
            expr = Expr::MethodCall {
                receiver: Box::new(expr),
                method,
                args,
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        match self.current_token().clone() {
            Token::Number(n, _) => {
                self.advance();
                // Consume any trailing unit (context only, ignored in expression values).
                self.consume_unit_token();
                Ok(Expr::Literal(n))
            }
            Token::Ident(name) => {
                let name = name.to_owned();
                self.advance();
                if self.current_is(Token::LParen) {
                    // Function call.
                    self.advance();
                    let args = self.parse_arg_list()?;
                    Ok(Expr::FuncCall { name, args })
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            Token::LParen => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect(Token::RParen)?;
                Ok(inner)
            }
            other => Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected expression, got {:?}", other),
            }),
        }
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>> {
        let mut args = Vec::new();
        if !self.current_is(Token::RParen) {
            args.push(self.parse_expr()?);
            while self.current_is(Token::Comma) {
                self.advance();
                args.push(self.parse_expr()?);
            }
        }
        self.expect(Token::RParen)?;
        Ok(args)
    }

    // ── Utilities ─────────────────────────────────────────────────────────

    fn current_token(&self) -> &Token<'src> {
        self.tokens.get(self.pos).map(|s| &s.token).unwrap_or(&Token::Eof)
    }

    fn peek_token(&self) -> Option<&Token<'src>> {
        self.tokens.get(self.pos + 1).map(|s| &s.token)
    }

    fn current_line(&self) -> usize {
        self.tokens.get(self.pos).map(|s| s.line).unwrap_or(0)
    }

    fn at_eof(&self) -> bool {
        matches!(self.current_token(), Token::Eof)
    }

    fn at_dedent_or_eof(&self) -> bool {
        matches!(self.current_token(), Token::Dedent | Token::Eof)
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() { self.pos += 1; }
    }

    fn current_is(&self, tok: Token) -> bool {
        *self.current_token() == tok
    }

    fn peek_is(&self, tok: Token) -> bool {
        self.peek_token().map_or(false, |t| *t == tok)
    }

    fn current_is_ident(&self, name: &str) -> bool {
        matches!(self.current_token(), Token::Ident(s) if *s == name)
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current_token(), Token::Newline) {
            self.advance();
        }
    }

    fn expect(&mut self, tok: Token<'src>) -> Result<()> {
        if *self.current_token() == tok {
            self.advance();
            Ok(())
        } else {
            Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected {:?}, got {:?}", tok, self.current_token()),
            })
        }
    }

    fn expect_newline(&mut self) -> Result<()> {
        match self.current_token() {
            Token::Newline => { self.advance(); Ok(()) }
            Token::Eof     => Ok(()),
            other => Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected newline, got {:?}", other),
            }),
        }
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

    fn expect_number(&mut self) -> Result<f64> {
        if let Token::Number(n, _) = *self.current_token() {
            self.advance();
            Ok(n)
        } else {
            Err(GawainError::Parse {
                line: self.current_line(),
                msg:  format!("expected number, got {:?}", self.current_token()),
            })
        }
    }

    /// Read everything until the next newline as a trimmed string.
    ///
    /// Uses the original source slice stored in each `Number` token so that
    /// version strings like `1.0.0` are reconstructed verbatim rather than
    /// re-formatted from the parsed f64 (which loses trailing ".0" segments).
    /// Fragments that start with `'.'` (e.g. the `.0` continuation of `1.0.0`)
    /// are appended without a preceding space.
    fn parse_rest_of_line_as_string(&mut self) -> String {
        let mut result = String::new();
        loop {
            match self.current_token() {
                Token::Newline | Token::Eof => break,
                Token::Ident(s) => {
                    let s = s.to_string();
                    if !result.is_empty() { result.push(' '); }
                    result.push_str(&s);
                    self.advance();
                }
                Token::Number(_, orig) => {
                    let orig = orig.to_string();
                    // Omit leading space for continuations like ".0" (part of "1.0.0").
                    if !result.is_empty() && !orig.starts_with('.') {
                        result.push(' ');
                    }
                    result.push_str(&orig);
                    self.advance();
                }
                Token::Dot => { result.push('.'); self.advance(); }
                Token::Minus => {
                    if !result.is_empty() { result.push(' '); }
                    result.push('-');
                    self.advance();
                }
                _ => { self.advance(); } // skip other punctuation in meta values
            }
        }
        result.trim().to_owned()
    }
}

/// Top-level entry point: lex + parse a Gawain-Script source string.
pub fn parse(source: &str) -> Result<Script> {
    let tokens = crate::lexer::lex(source);
    Parser::new(&tokens).parse()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SCRIPT: &str = r#"
meta
    name: SpaceEcho
    author: Gawain Audio
    version: 1.0.0

params
    time: 500ms [10ms..2000ms step 10ms]
    feedback: 40% [0%..95% step 1%]
    cutoff: 2000Hz [200Hz..8000Hz step 100Hz]

process_unified(input)
    wet = input.delay(time, feedback)
    output = wet.lowpass(cutoff)
    return output

process_stereo(input_L, input_R)
    wet_L = input_L.delay(time, feedback)
    wet_R = input_R.delay(time, feedback)
    out_L = wet_L.lowpass(cutoff)
    out_R = wet_R.lowpass(cutoff)
    return out_L, out_R
"#;

    #[test]
    fn parse_sample_script() {
        let script = parse(SAMPLE_SCRIPT).expect("should parse without error");
        assert_eq!(script.meta.name, "SpaceEcho");
        assert_eq!(script.meta.author, "Gawain Audio");
        assert_eq!(script.params.len(), 3);
        assert_eq!(script.params[0].name, "time");
        assert_eq!(script.params[0].default.number, 500.0);
        assert_eq!(script.params[0].default.unit, AudioUnit::Ms);
        assert!(script.process_unified.is_some());
        assert!(script.process_stereo.is_some());
    }

    #[test]
    fn process_unified_body() {
        let script = parse(SAMPLE_SCRIPT).unwrap();
        let block  = script.process_unified.unwrap();
        assert_eq!(block.input_name, "input");
        assert_eq!(block.body.len(), 3); // wet=, output=, return
    }
}
