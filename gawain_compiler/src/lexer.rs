/// Raw token types produced by the lexer.
///
/// The lexer is purely additive — it never allocates a `Vec`; token
/// positions are byte offsets into the source string.
#[derive(Debug, Clone, PartialEq)]
pub enum Token<'src> {
    // Keywords
    Meta,
    Params,
    ProcessUnified,
    ProcessStereo,
    Return,

    // Literals & identifiers
    Ident(&'src str),
    /// Parsed floating-point value plus the original source slice (e.g. `"1.0"`).
    /// The source slice lets the meta-value reconstructor rebuild dotted strings
    /// like version numbers (`1.0.0`) without losing formatting.
    Number(f64, &'src str),
    Str(&'src str),

    // Unit suffixes (attached directly after a number, no whitespace)
    UnitHz,
    UnitMs,
    UnitSeconds,
    UnitPercent,
    UnitDb,

    // Punctuation
    Colon,
    Comma,
    Dot,
    Eq,
    LParen,
    RParen,
    LBracket,
    RBracket,
    DotDot,     // ..
    StarStar,   // **
    Plus,
    Minus,
    Star,
    Slash,

    // Indentation helpers
    Newline,
    Indent,   // increase
    Dedent,   // decrease
    Eof,
}

/// Lightweight token span carrying source position.
#[derive(Debug, Clone, PartialEq)]
pub struct Spanned<'src> {
    pub token: Token<'src>,
    pub line:  usize,
    pub col:   usize,
}

/// Produce a flat `Vec<Spanned>` from source text.
///
/// This is a hand-written lexer; no allocation inside the inner loop beyond
/// the output `Vec` itself (which is allocated once on the control thread).
pub fn lex<'src>(source: &'src str) -> Vec<Spanned<'src>> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let mut pos   = 0usize;
    let mut line  = 1usize;
    let mut col   = 1usize;
    // Indentation stack: tracks the column of each open indent level.
    let mut indent_stack: Vec<usize> = vec![0];

    while pos < bytes.len() {
        // ── Newline handling (significant whitespace) ─────────────────────
        if bytes[pos] == b'\n' {
            tokens.push(Spanned { token: Token::Newline, line, col });
            pos  += 1;
            line += 1;
            col   = 1;

            // Peek at the indentation of the next non-empty line.
            let indent = count_indent(source, pos);
            // Skip blank lines.
            if pos + indent < bytes.len() && bytes[pos + indent] == b'\n' {
                continue;
            }

            let current_indent = *indent_stack.last().unwrap_or(&0);
            if indent > current_indent {
                indent_stack.push(indent);
                tokens.push(Spanned { token: Token::Indent, line, col });
            } else {
                while *indent_stack.last().unwrap_or(&0) > indent {
                    indent_stack.pop();
                    tokens.push(Spanned { token: Token::Dedent, line, col });
                }
            }
            continue;
        }

        // ── Skip horizontal whitespace ────────────────────────────────────
        if bytes[pos] == b' ' || bytes[pos] == b'\t' || bytes[pos] == b'\r' {
            pos += 1;
            col += 1;
            continue;
        }

        // ── Comments (#) ──────────────────────────────────────────────────
        if bytes[pos] == b'#' {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }

        let tok_col = col;

        // ── Numbers (including unit suffix) ───────────────────────────────
        if bytes[pos].is_ascii_digit() || (bytes[pos] == b'.' && pos + 1 < bytes.len() && bytes[pos + 1].is_ascii_digit()) {
            let start = pos;
            // Consume at most one decimal point so that `1.0.0` does not get
            // swallowed as a single malformed token.
            let mut has_dot = false;
            while pos < bytes.len() {
                let b = bytes[pos];
                if b.is_ascii_digit() {
                    pos += 1;
                } else if b == b'.' && !has_dot
                    && pos + 1 < bytes.len()
                    && bytes[pos + 1].is_ascii_digit()
                {
                    has_dot = true;
                    pos += 1;
                } else {
                    break;
                }
            }
            let orig = &source[start..pos]; // original source text, e.g. "1.0" or ".0"
            let n: f64 = orig.parse().unwrap_or(0.0);
            col += pos - start;

            // Optional unit suffix immediately after the number.
            let unit = consume_unit(bytes, &mut pos, &mut col);
            if let Some(u) = unit {
                tokens.push(Spanned { token: Token::Number(n, orig), line, col: tok_col });
                tokens.push(Spanned { token: u, line, col });
            } else {
                tokens.push(Spanned { token: Token::Number(n, orig), line, col: tok_col });
            }
            continue;
        }

        // ── Identifiers & keywords ────────────────────────────────────────
        if bytes[pos].is_ascii_alphabetic() || bytes[pos] == b'_' {
            let start = pos;
            while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
            }
            col += pos - start;
            let word = &source[start..pos];
            let tok = match word {
                "meta"             => Token::Meta,
                "params"           => Token::Params,
                "process_unified"  => Token::ProcessUnified,
                "process_stereo"   => Token::ProcessStereo,
                "return"           => Token::Return,
                _                  => Token::Ident(word),
            };
            tokens.push(Spanned { token: tok, line, col: tok_col });
            continue;
        }

        // ── Two-character punctuation ─────────────────────────────────────
        if pos + 1 < bytes.len() {
            match (bytes[pos], bytes[pos + 1]) {
                (b'.', b'.') => {
                    tokens.push(Spanned { token: Token::DotDot, line, col: tok_col });
                    pos += 2; col += 2; continue;
                }
                (b'*', b'*') => {
                    tokens.push(Spanned { token: Token::StarStar, line, col: tok_col });
                    pos += 2; col += 2; continue;
                }
                _ => {}
            }
        }

        // ── Single-character punctuation ──────────────────────────────────
        let tok = match bytes[pos] {
            b':' => Token::Colon,
            b',' => Token::Comma,
            b'.' => Token::Dot,
            b'=' => Token::Eq,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            b'[' => Token::LBracket,
            b']' => Token::RBracket,
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'*' => Token::Star,
            b'/' => Token::Slash,
            b'%' => Token::UnitPercent,
            _other => {
                // Unknown character — skip silently (could emit a warning).
                pos += 1; col += 1;
                continue;
            }
        };
        tokens.push(Spanned { token: tok, line, col: tok_col });
        pos += 1;
        col += 1;
    }

    tokens.push(Spanned { token: Token::Eof, line, col });
    tokens
}

/// Count leading spaces/tabs on the line starting at `pos`.
fn count_indent(source: &str, pos: usize) -> usize {
    let bytes = source.as_bytes();
    let mut n = 0;
    let mut p = pos;
    while p < bytes.len() && (bytes[p] == b' ' || bytes[p] == b'\t') {
        n += 1;
        p += 1;
    }
    n
}

/// Try to consume a unit suffix immediately after a number token.
/// Returns the unit token if recognized, advancing `pos` and `col`.
fn consume_unit<'src>(bytes: &[u8], pos: &mut usize, col: &mut usize) -> Option<Token<'src>> {
    // Read alphabetic chars at current position.
    let start = *pos;
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end == start {
        // No alphabetic suffix; check for bare '%'.
        if *pos < bytes.len() && bytes[*pos] == b'%' {
            *col += 1;
            *pos += 1;
            return Some(Token::UnitPercent);
        }
        return None;
    }
    let suffix = core::str::from_utf8(&bytes[start..end]).ok()?;
    let unit = match suffix {
        "Hz" | "hz" => Token::UnitHz,
        "ms" | "MS" => Token::UnitMs,
        "s"         => Token::UnitSeconds,
        "dB" | "db" => Token::UnitDb,
        _           => return None,
    };
    *col += end - start;
    *pos  = end;
    Some(unit)
}
