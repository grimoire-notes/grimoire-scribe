//! Grimacs's init file read as data (Rust only, Grimacs, issue #548; docs/GRIMACS-INIT.md): the forms of Emacs
//! Lisp's reader that an init file has, pure. Text in; out come the forms, each with its first line, and the read
//! errors, each with the line where reading starts again (the next line that starts with `(`, as a person would look
//! for the next form). It never fails as a whole, reads no file and evaluates nothing (grimacsinit.rs gives the forms
//! their meaning).
//!
//! - Lists, dotted pairs, vectors, strings (Emacs's escapes), symbols and keywords, integers, floats, characters,
//!   `'x`, `#'x`, `` `x `` and `,x`; `;` comments, a BOM and CRLF.
//! - Bounds: 64 levels of nesting, 10,000 top-level forms, a string of 16 KiB, a list of 4096 members, a symbol of
//!   128 bytes, an integer of 64 bits. Each gives one error, and that kind of error is not repeated.

/// The most levels a form nests (lists, vectors and quotes), the most top-level forms, the longest string in bytes,
/// the most members of one list and the longest symbol in bytes.
pub const NEST_MAX: usize = 64;
pub const FORMS_MAX: usize = 10_000;
pub const STRING_MAX: usize = 16 * 1024;
pub const LIST_MAX: usize = 4096;
pub const SYMBOL_MAX: usize = 128;

/// One form as read, each part with the line (from 1) it starts on.
#[derive(Clone, Debug, PartialEq)]
pub enum Sexp {
    List(u32, Vec<Sexp>),
    /// `(a b . c)`: the members before the dot, and the tail
    Dotted(u32, Vec<Sexp>, Box<Sexp>),
    Vector(u32, Vec<Sexp>),
    Str(u32, String),
    /// a symbol or a keyword (`:custom`), as written (escapes taken)
    Sym(u32, String),
    Int(u32, i64),
    Float(u32, f64),
    /// `?a`: the character's code with Emacs's modifier bits
    Char(u32, i64),
    /// `'x`
    Quote(u32, Box<Sexp>),
    /// `#'x`
    Function(u32, Box<Sexp>),
    /// `` `x ``
    Backquote(u32, Box<Sexp>),
    /// `,x` and `,@x`
    Unquote(u32, Box<Sexp>),
}

impl Sexp {
    /// The line the form starts on.
    pub fn line(&self) -> u32 {
        match self {
            Sexp::List(l, _)
            | Sexp::Dotted(l, _, _)
            | Sexp::Vector(l, _)
            | Sexp::Str(l, _)
            | Sexp::Sym(l, _)
            | Sexp::Int(l, _)
            | Sexp::Float(l, _)
            | Sexp::Char(l, _)
            | Sexp::Quote(l, _)
            | Sexp::Function(l, _)
            | Sexp::Backquote(l, _)
            | Sexp::Unquote(l, _) => *l,
        }
    }

    /// A symbol's name.
    pub fn sym(&self) -> Option<&str> {
        match self {
            Sexp::Sym(_, s) => Some(s),
            _ => None,
        }
    }

    /// A string's text.
    pub fn str(&self) -> Option<&str> {
        match self {
            Sexp::Str(_, s) => Some(s),
            _ => None,
        }
    }

    /// A proper list's members (`()` read as the symbol nil has none: Some(&[])).
    pub fn items(&self) -> Option<&[Sexp]> {
        match self {
            Sexp::List(_, v) => Some(v),
            Sexp::Sym(_, s) if s == "nil" => Some(&[]),
            _ => None,
        }
    }

    /// The symbol a list starts with: `setq` for `(setq a 1)`.
    pub fn head(&self) -> Option<&str> {
        match self {
            Sexp::List(_, v) => v.first().and_then(Sexp::sym),
            _ => None,
        }
    }

    /// The form inside every `'`, `#'` and `` ` `` before it.
    pub fn unquoted(&self) -> &Sexp {
        let mut x = self;
        while let Sexp::Quote(_, y) | Sexp::Function(_, y) | Sexp::Backquote(_, y) = x {
            x = y;
        }
        x
    }

    /// Whether it is a quoted form (`'x`, `#'x` or `` `x ``).
    pub fn is_quoted(&self) -> bool {
        matches!(self, Sexp::Quote(..) | Sexp::Function(..) | Sexp::Backquote(..))
    }

    /// Emacs's nil: the symbol, or an empty list.
    pub fn is_nil(&self) -> bool {
        match self {
            Sexp::Sym(_, s) => s == "nil",
            Sexp::List(_, v) => v.is_empty(),
            _ => false,
        }
    }

    /// The form printed as Emacs's prin1 prints it, cut at `max` bytes (an ellipsis after a cut).
    pub fn print(&self, max: usize) -> String {
        let mut out = String::new();
        print_into(self, &mut out, max + 1);
        if out.len() > max {
            let mut k = max.min(out.len());
            while !out.is_char_boundary(k) {
                k -= 1;
            }
            out.truncate(k);
            out.push_str("...");
        }
        out
    }
}

fn print_into(x: &Sexp, out: &mut String, max: usize) {
    if out.len() > max {
        return;
    }
    let list = |out: &mut String, v: &[Sexp], open: char, close: char, tail: Option<&Sexp>| {
        out.push(open);
        for (k, y) in v.iter().enumerate() {
            if k > 0 {
                out.push(' ');
            }
            print_into(y, out, max);
            if out.len() > max {
                return;
            }
        }
        if let Some(t) = tail {
            out.push_str(" . ");
            print_into(t, out, max);
        }
        out.push(close);
    };
    match x {
        Sexp::List(_, v) if v.is_empty() => out.push_str("nil"),
        Sexp::List(_, v) => list(out, v, '(', ')', None),
        Sexp::Dotted(_, v, t) => list(out, v, '(', ')', Some(t)),
        Sexp::Vector(_, v) => list(out, v, '[', ']', None),
        Sexp::Str(_, s) => {
            out.push('"');
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Sexp::Sym(_, s) => out.push_str(s),
        Sexp::Int(_, n) | Sexp::Char(_, n) => out.push_str(&n.to_string()),
        Sexp::Float(_, f) => out.push_str(&float_text(*f)),
        Sexp::Quote(_, y) => {
            out.push('\'');
            print_into(y, out, max);
        }
        Sexp::Function(_, y) => {
            out.push_str("#'");
            print_into(y, out, max);
        }
        Sexp::Backquote(_, y) => {
            out.push('`');
            print_into(y, out, max);
        }
        Sexp::Unquote(_, y) => {
            out.push(',');
            print_into(y, out, max);
        }
    }
}

/// A float as Emacs prints one: `0.5`, `1.0`, `1e+20`.
pub fn float_text(f: f64) -> String {
    if f.is_finite() && f == f.trunc() && f.abs() < 1e16 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

/// Which bound a read reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Nesting,
    Forms,
    String,
    List,
    Symbol,
    Number,
}

impl Limit {
    /// The bound in words, for `Limit reached: %s` (English, as Emacs's own texts in the file are).
    pub fn what(self) -> &'static str {
        match self {
            Limit::Nesting => "64 levels of nesting",
            Limit::Forms => "10000 forms in a file",
            Limit::String => "16 KiB in a string",
            Limit::List => "4096 members in a list",
            Limit::Symbol => "128 bytes in a name",
            Limit::Number => "an integer of 64 bits",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Why a form could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadErrKind {
    /// a list or vector not closed, a stray `)` or `]`, a dot out of place
    Unbalanced,
    /// a string not closed
    StringOpen,
    Limit(Limit),
}

/// A form that could not be read: the line it starts on, why, and the line reading starts again at (for Forms: the
/// line of the first form left unread, where reading stops).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadErr {
    pub line: u32,
    pub kind: ReadErrKind,
    pub resume: u32,
}

/// The reader over one text.
struct Rd<'a> {
    t: &'a str,
    s: &'a [u8],
    pos: usize,
    line: u32,
    /// a string read before ran to the end without its closing `"` from here: one starting later will too
    open_from: Option<usize>,
    /// every form read whole, as (start, end) in bytes (last_sexp_start's)
    spans: Option<Vec<(usize, usize)>>,
}

/// Whether a byte ends a symbol or a number (Emacs's lread.c: white space and `"';()[]#`,`).
fn delim(c: u8) -> bool {
    c <= b' ' || b"\"';()[]#`,".contains(&c)
}

impl Rd<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn peek_at(&self, k: usize) -> Option<u8> {
        self.s.get(self.pos + k).copied()
    }

    /// The character at pos, and its length in bytes (pos is always on a character's start).
    fn char_here(&self) -> Option<(char, usize)> {
        let c = self.t.get(self.pos..)?.chars().next()?;
        Some((c, c.len_utf8()))
    }

    /// White space and `;` comments skipped, lines counted.
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            match c {
                b'\n' => {
                    self.line += 1;
                    self.pos += 1;
                }
                b';' => {
                    while self.peek().is_some_and(|c| c != b'\n') {
                        self.pos += 1;
                    }
                }
                c if c <= b' ' => self.pos += 1,
                _ => {
                    // (a no-break space or another Unicode space between forms: skipped as Emacs does)
                    match self.char_here() {
                        Some((ch, n)) if ch.is_whitespace() => self.pos += n,
                        _ => return,
                    }
                }
            }
        }
    }

    /// One form at `depth` containers deep (its span noted when spans are kept).
    fn read(&mut self, depth: usize) -> Result<Sexp, ReadErrKind> {
        self.skip_ws();
        let start = self.pos;
        let x = self.read_form(depth)?;
        if let Some(v) = self.spans.as_mut() {
            v.push((start, self.pos));
        }
        Ok(x)
    }

    fn read_form(&mut self, depth: usize) -> Result<Sexp, ReadErrKind> {
        let line = self.line;
        let Some(c) = self.peek() else { return Err(ReadErrKind::Unbalanced) };
        let nest = |depth: usize| if depth >= NEST_MAX { Err(ReadErrKind::Limit(Limit::Nesting)) } else { Ok(()) };
        match c {
            b'(' | b'[' => {
                nest(depth)?;
                self.pos += 1;
                self.seq(depth, line, c == b'[')
            }
            b')' | b']' => Err(ReadErrKind::Unbalanced),
            b'"' => self.string().map(|s| Sexp::Str(line, s)),
            b'\'' | b'`' | b',' => {
                nest(depth)?;
                self.pos += 1;
                if c == b',' && self.peek() == Some(b'@') {
                    self.pos += 1;
                }
                let x = Box::new(self.read(depth + 1)?);
                Ok(match c {
                    b'\'' => Sexp::Quote(line, x),
                    b'`' => Sexp::Backquote(line, x),
                    _ => Sexp::Unquote(line, x),
                })
            }
            b'#' if self.peek_at(1) == Some(b'\'') => {
                nest(depth)?;
                self.pos += 2;
                Ok(Sexp::Function(line, Box::new(self.read(depth + 1)?)))
            }
            b'#' if matches!(self.peek_at(1), Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B')) => {
                let radix = match self.peek_at(1) {
                    Some(b'x' | b'X') => 16,
                    Some(b'o' | b'O') => 8,
                    _ => 2,
                };
                self.pos += 2;
                let start = self.pos;
                while self.peek().is_some_and(|c| !delim(c)) {
                    self.pos += 1;
                }
                let tok = &self.t[start..self.pos];
                let (neg, digits) = match tok.strip_prefix('-') {
                    Some(d) => (true, d),
                    None => (false, tok.strip_prefix('+').unwrap_or(tok)),
                };
                match i64::from_str_radix(digits, radix) {
                    Ok(n) => Ok(Sexp::Int(line, if neg { -n } else { n })),
                    Err(e) if matches!(e.kind(), std::num::IntErrorKind::PosOverflow) => Err(ReadErrKind::Limit(Limit::Number)),
                    Err(_) => Ok(Sexp::Sym(line, format!("#{}{tok}", self.t.as_bytes()[start - 1] as char))),
                }
            }
            b'?' => {
                self.pos += 1;
                self.char_lit().map(|n| Sexp::Char(line, n))
            }
            _ => self.atom(line),
        }
    }

    /// A list's or a vector's members up to its `)` or `]` (the opening one read).
    fn seq(&mut self, depth: usize, line: u32, vector: bool) -> Result<Sexp, ReadErrKind> {
        let close = if vector { b']' } else { b')' };
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            let Some(c) = self.peek() else { return Err(ReadErrKind::Unbalanced) };
            if c == close {
                self.pos += 1;
                return Ok(if vector { Sexp::Vector(line, items) } else { Sexp::List(line, items) });
            }
            if c == b')' || c == b']' {
                return Err(ReadErrKind::Unbalanced);
            }
            if c == b'.' && !vector && self.peek_at(1).is_none_or(delim) {
                if items.is_empty() {
                    return Err(ReadErrKind::Unbalanced);
                }
                self.pos += 1;
                let tail = self.read(depth + 1)?;
                self.skip_ws();
                if self.peek() != Some(b')') {
                    return Err(ReadErrKind::Unbalanced);
                }
                self.pos += 1;
                return Ok(Sexp::Dotted(line, items, Box::new(tail)));
            }
            if items.len() >= LIST_MAX {
                return Err(ReadErrKind::Limit(Limit::List));
            }
            items.push(self.read(depth + 1)?);
        }
    }

    /// A string's text up to its closing `"` (the opening one at pos), Emacs's escapes taken.
    fn string(&mut self) -> Result<String, ReadErrKind> {
        if self.open_from.is_some_and(|p| self.pos >= p) {
            return Err(ReadErrKind::StringOpen);
        }
        let from = self.pos;
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                self.open_from = Some(from);
                return Err(ReadErrKind::StringOpen);
            };
            match c {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    match self.peek() {
                        None => continue,
                        Some(b'\n') => {
                            self.line += 1;
                            self.pos += 1;
                        }
                        Some(b' ') => self.pos += 1,
                        Some(b'\r') if self.peek_at(1) == Some(b'\n') => {
                            self.line += 1;
                            self.pos += 2;
                        }
                        Some(_) => match self.escape(true, 0) {
                            Ok(n) => push_code(&mut out, n),
                            Err(_) => {
                                self.open_from = Some(from);
                                return Err(ReadErrKind::StringOpen);
                            }
                        },
                    }
                }
                b'\r' if self.peek_at(1) == Some(b'\n') => self.pos += 1,
                b'\n' => {
                    self.line += 1;
                    self.pos += 1;
                    out.push('\n');
                }
                _ => {
                    let (ch, n) = self.char_here().unwrap_or(('\u{fffd}', 1));
                    self.pos += n;
                    out.push(ch);
                }
            }
            if out.len() > STRING_MAX {
                return Err(ReadErrKind::Limit(Limit::String));
            }
        }
    }

    /// The character after a `\` (at pos), with Emacs's escapes: `\n \t \r \e \s \d \a \b \f \v`, `\C-x` and `\^x`,
    /// `\M-x` (in a string, ESC then x, as a key string means it), `\S-x` and `\s-x` (in a character), `\NNN` octal,
    /// `\xN...` hex, `\uXXXX`, `\UXXXXXXXX`; any other character stands for itself.
    fn escape(&mut self, in_string: bool, mods: u32) -> Result<i64, ReadErrKind> {
        let Some((c, n)) = self.char_here() else { return Err(ReadErrKind::Unbalanced) };
        // (modifiers on modifiers: `\C-\M-x` has two; a long run is no character)
        if mods > 6 {
            return Err(ReadErrKind::Unbalanced);
        }
        let modifier = |rd: &Self| rd.peek_at(1) == Some(b'-');
        let plain = |code: i64| Ok(code);
        match c {
            'n' => {
                self.pos += 1;
                plain(10)
            }
            't' => {
                self.pos += 1;
                plain(9)
            }
            'r' => {
                self.pos += 1;
                plain(13)
            }
            'e' => {
                self.pos += 1;
                plain(27)
            }
            'a' => {
                self.pos += 1;
                plain(7)
            }
            'b' => {
                self.pos += 1;
                plain(8)
            }
            'f' => {
                self.pos += 1;
                plain(12)
            }
            'v' => {
                self.pos += 1;
                plain(11)
            }
            'd' => {
                self.pos += 1;
                plain(127)
            }
            's' if !modifier(self) || in_string => {
                // (`\s` is a space; `\s-x` is Super only in a character)
                self.pos += 1;
                plain(32)
            }
            'C' if modifier(self) => {
                self.pos += 2;
                let x = self.modified(in_string, mods)?;
                Ok(control(x))
            }
            '^' => {
                self.pos += 1;
                let x = self.modified(in_string, mods)?;
                Ok(control(x))
            }
            'M' if modifier(self) => {
                self.pos += 2;
                let x = self.modified(in_string, mods)?;
                Ok(if in_string { META_IN_STRING | x } else { x | (1 << 27) })
            }
            'S' if modifier(self) => {
                self.pos += 2;
                Ok(self.modified(in_string, mods)? | (1 << 25))
            }
            's' => {
                self.pos += 2;
                Ok(self.modified(in_string, mods)? | (1 << 23))
            }
            '0'..='7' => {
                let mut v = 0i64;
                for _ in 0..3 {
                    match self.peek() {
                        Some(d @ b'0'..=b'7') => {
                            v = v * 8 + (d - b'0') as i64;
                            self.pos += 1;
                        }
                        _ => break,
                    }
                }
                Ok(v)
            }
            'x' => {
                self.pos += 1;
                let mut v = 0i64;
                while let Some(d) = self.peek().and_then(|d| (d as char).to_digit(16)) {
                    v = v.saturating_mul(16).saturating_add(d as i64).min(0x3f_ffff);
                    self.pos += 1;
                }
                Ok(v)
            }
            'u' | 'U' => {
                self.pos += 1;
                let want = if c == 'u' { 4 } else { 8 };
                let mut v = 0i64;
                for _ in 0..want {
                    match self.peek().and_then(|d| (d as char).to_digit(16)) {
                        Some(d) => {
                            v = v * 16 + d as i64;
                            self.pos += 1;
                        }
                        None => break,
                    }
                }
                Ok(v.min(0x3f_ffff))
            }
            '\n' => {
                self.line += 1;
                self.pos += 1;
                Ok(10)
            }
            _ => {
                self.pos += n;
                Ok(c as i64)
            }
        }
    }

    /// The character a modifier applies to: itself, or another escape.
    fn modified(&mut self, in_string: bool, mods: u32) -> Result<i64, ReadErrKind> {
        match self.peek() {
            None => Err(ReadErrKind::Unbalanced),
            Some(b'\\') => {
                self.pos += 1;
                self.escape(in_string, mods + 1)
            }
            Some(b'\n') => {
                self.line += 1;
                self.pos += 1;
                Ok(10)
            }
            Some(_) => {
                let (ch, n) = self.char_here().unwrap_or(('\u{fffd}', 1));
                self.pos += n;
                Ok(ch as i64)
            }
        }
    }

    /// A character after `?`.
    fn char_lit(&mut self) -> Result<i64, ReadErrKind> {
        match self.peek() {
            None => Err(ReadErrKind::Unbalanced),
            Some(b'\\') => {
                self.pos += 1;
                self.escape(false, 0)
            }
            Some(b'\n') => {
                self.line += 1;
                self.pos += 1;
                Ok(10)
            }
            Some(_) => {
                let (ch, n) = self.char_here().unwrap_or(('\u{fffd}', 1));
                self.pos += n;
                Ok(ch as i64)
            }
        }
    }

    /// A symbol or a number: the bytes up to a delimiter, a `\` taking the next character into a symbol.
    fn atom(&mut self, line: u32) -> Result<Sexp, ReadErrKind> {
        let mut name = String::new();
        let mut escaped = false;
        while let Some(c) = self.peek() {
            if c == b'\\' {
                self.pos += 1;
                escaped = true;
                match self.char_here() {
                    Some((ch, n)) => {
                        if ch == '\n' {
                            self.line += 1;
                        }
                        self.pos += n;
                        name.push(ch);
                    }
                    None => break,
                }
            } else if delim(c) {
                // (a `#` in a name is part of it, as `a#b` reads; `#'` and `#x` were taken by read)
                if c != b'#' {
                    break;
                }
                self.pos += 1;
                name.push('#');
            } else {
                let (ch, n) = self.char_here().unwrap_or(('\u{fffd}', 1));
                if n > 1 && ch.is_whitespace() {
                    break;
                }
                self.pos += n;
                name.push(ch);
            }
            if name.len() > SYMBOL_MAX {
                return Err(ReadErrKind::Limit(Limit::Symbol));
            }
        }
        if name.is_empty() {
            // (nothing a form can start with: a lone delimiter the cases above did not take)
            self.pos += 1;
            return Err(ReadErrKind::Unbalanced);
        }
        if !escaped {
            if let Some(n) = number(&name) {
                return n.map(|n| match n {
                    Num::Int(i) => Sexp::Int(line, i),
                    Num::Float(f) => Sexp::Float(line, f),
                });
            }
        }
        Ok(Sexp::Sym(line, name))
    }
}

/// `\M-x` inside a string: the bit a string's character keeps for Meta, read back as ESC then the character.
const META_IN_STRING: i64 = 1 << 27;

/// A character code put into a string: `\M-x` as ESC and x; a code that is no character as U+FFFD.
fn push_code(out: &mut String, n: i64) {
    if n & META_IN_STRING != 0 {
        out.push('\u{1b}');
    }
    let n = n & !(META_IN_STRING | (1 << 26) | (1 << 25) | (1 << 23));
    out.push(u32::try_from(n).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'));
}

/// Control applied to a character, as Emacs does: `?` is DEL, `@` to `_` and the letters fold to 0..31; anything
/// else keeps the control bit.
fn control(x: i64) -> i64 {
    let base = x & 0x3f_ffff;
    let bits = x & !0x3f_ffff;
    let c = match base {
        63 => 127,
        64..=95 => base - 64,
        97..=122 => base - 96,
        _ => return x | (1 << 26),
    };
    c | bits
}

enum Num {
    Int(i64),
    Float(f64),
}

/// A token read as a number: `[+-]digits[.]` an integer, `[+-][digits].digits[e[+-]digits]` or `digits e digits`
/// a float. None: a symbol. Some(Err) when an integer is past 64 bits.
fn number(tok: &str) -> Option<Result<Num, ReadErrKind>> {
    let b = tok.as_bytes();
    let body = match b.first() {
        Some(b'+' | b'-') => &tok[1..],
        _ => tok,
    };
    if body.is_empty() {
        return None;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let int_part = body.strip_suffix('.').unwrap_or(body);
    if digits(int_part) {
        let t = tok.strip_suffix('.').unwrap_or(tok);
        return Some(t.parse::<i64>().map(Num::Int).map_err(|_| ReadErrKind::Limit(Limit::Number)));
    }
    let (mant, exp) = match body.find(['e', 'E']) {
        Some(k) => (&body[..k], Some(&body[k + 1..])),
        None => (body, None),
    };
    let mant_ok = match mant.split_once('.') {
        Some((i, f)) => (i.is_empty() || digits(i)) && digits(f),
        None => exp.is_some() && digits(mant),
    };
    let exp_ok = exp.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    if !mant_ok || !exp_ok {
        return None;
    }
    tok.parse::<f64>().ok().map(|f| Ok(Num::Float(f)))
}

/// Where reading starts again after a form that could not be read, which started at `start` on `line`: the next
/// line that starts with `(`, and its number (the end and the line after the last when there is none).
fn resync(t: &str, start: usize, line: u32) -> (usize, u32) {
    let mut p = start;
    let mut l = line;
    while let Some(k) = t[p..].find('\n') {
        p += k + 1;
        l += 1;
        if t.as_bytes().get(p) == Some(&b'(') {
            return (p, l);
        }
    }
    (t.len(), l)
}

/// Every top-level form of `text`, with the line each starts on, and the errors: a form that cannot be read is
/// skipped to the next line that starts with `(`. A BOM is skipped. At most FORMS_MAX forms are read.
pub fn read_all(text: &str) -> (Vec<(Sexp, u32)>, Vec<ReadErr>) {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut r = Rd { t, s: t.as_bytes(), pos: 0, line: 1, open_from: None, spans: None };
    let mut forms = Vec::new();
    let mut errs = Vec::new();
    let mut said = [false; 6];
    loop {
        r.skip_ws();
        if r.pos >= r.s.len() {
            break;
        }
        let (start, line) = (r.pos, r.line);
        if forms.len() >= FORMS_MAX {
            errs.push(ReadErr { line, kind: ReadErrKind::Limit(Limit::Forms), resume: line });
            break;
        }
        match r.read(0) {
            Ok(x) => forms.push((x, line)),
            Err(kind) => {
                let (pos, l) = resync(t, start, line);
                // (a string open from past the next column-0 paren is a later form's: this one's list is not closed)
                let kind = match kind {
                    ReadErrKind::StringOpen if r.open_from.is_some_and(|p| p >= pos) => ReadErrKind::Unbalanced,
                    k => k,
                };
                r.pos = pos;
                r.line = l;
                if let ReadErrKind::Limit(lim) = kind {
                    if std::mem::replace(&mut said[lim.index()], true) {
                        continue;
                    }
                }
                errs.push(ReadErr { line, kind, resume: l });
            }
        }
    }
    (forms, errs)
}

/// One form read from the start of `text` (M-: and C-x C-e): None when there is none or it cannot be read.
pub fn read_one(text: &str) -> Option<Sexp> {
    let (forms, errs) = read_all(text);
    if !errs.is_empty() {
        return None;
    }
    forms.into_iter().next().map(|(x, _)| x)
}

/// The start of the form that ends last before `at` in `text` (C-x C-e's last sexp): the forms from the top-level
/// form `at` is in (the last line before it that starts with `(`) are read up to `at`, and the one that ends last,
/// the outermost of those, is it. None when no form ends before `at`.
pub fn last_sexp_start(text: &str, at: usize) -> Option<usize> {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let head = &text[..at];
    let top = if head.starts_with('(') { 0 } else { head.rfind("\n(").map_or(0, |p| p + 1) };
    let sub = &head[top..];
    let mut r = Rd { t: sub, s: sub.as_bytes(), pos: 0, line: 1, open_from: None, spans: Some(Vec::new()) };
    loop {
        r.skip_ws();
        if r.pos >= r.s.len() || r.read(0).is_err() {
            break;
        }
    }
    let spans = r.spans.unwrap_or_default();
    let end = spans.iter().map(|s| s.1).max()?;
    spans.iter().filter(|s| s.1 == end).map(|s| s.0 + top).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Sexp {
        let (forms, errs) = read_all(text);
        assert!(errs.is_empty(), "{text}: {errs:?}");
        assert_eq!(forms.len(), 1, "{text}: {forms:?}");
        forms.into_iter().next().unwrap().0
    }

    fn sym(s: &str) -> Sexp {
        Sexp::Sym(1, s.into())
    }

    #[test]
    fn lists_dotted_pairs_and_vectors() {
        assert_eq!(one("(a b)"), Sexp::List(1, vec![sym("a"), sym("b")]));
        assert_eq!(one("()").items(), Some(&[][..]));
        assert_eq!(one("(a . b)"), Sexp::Dotted(1, vec![sym("a")], Box::new(sym("b"))));
        assert_eq!(one("(a b . c)"), Sexp::Dotted(1, vec![sym("a"), sym("b")], Box::new(sym("c"))));
        assert_eq!(one("(\"\\\\.txt\\\\'\" . org-mode)").print(80), "(\"\\\\.txt\\\\'\" . org-mode)");
        assert_eq!(one("[f5]"), Sexp::Vector(1, vec![sym("f5")]));
        assert_eq!(one("[remap kill-buffer]"), Sexp::Vector(1, vec![sym("remap"), sym("kill-buffer")]));
        // (a dot inside a name is part of it)
        assert_eq!(one("(a.b)"), Sexp::List(1, vec![sym("a.b")]));
        // (a dot with nothing before it, or more than one thing after it: unbalanced)
        for bad in ["(. b)", "(a . b c)"] {
            let (forms, errs) = read_all(bad);
            assert!(forms.is_empty(), "{bad}");
            assert_eq!(errs[0].kind, ReadErrKind::Unbalanced, "{bad}");
        }
    }

    #[test]
    fn strings_take_emacs_escapes() {
        let s = |t: &str| one(t).str().unwrap().to_string();
        assert_eq!(s(r#""a\nb\tc""#), "a\nb\tc");
        assert_eq!(s(r#""\\ \" \e \s \d""#), "\\ \" \u{1b}   \u{7f}");
        assert_eq!(s(r#""\C-ct""#), "\u{3}t");
        assert_eq!(s(r#""\^x""#), "\u{18}");
        assert_eq!(s(r#""\M-x""#), "\u{1b}x");
        assert_eq!(s(r#""\C-\M-a""#), "\u{1b}\u{1}");
        assert_eq!(s(r#""\101\0""#), "A\u{0}");
        assert_eq!(s(r#""\x41\x7a""#), "Az");
        assert_eq!(s(r#""ét\U0001F600""#), "ét\u{1F600}");
        assert_eq!(s("\"a\\\nb\""), "ab");
        assert_eq!(s("\"line\nnext\""), "line\nnext");
        assert_eq!(s("\"crlf\r\nnext\""), "crlf\nnext");
        assert_eq!(s(r#""\q""#), "q");
        // (the escapes in `"\\.txt\\'"`, auto-mode-alist's usual form)
        assert_eq!(s(r#""\\.txt\\'""#), "\\.txt\\'");
    }

    #[test]
    fn symbols_keywords_and_their_bound() {
        assert_eq!(one(":custom"), sym(":custom"));
        assert_eq!(one("my/inbox"), sym("my/inbox"));
        assert_eq!(one("org-roam-node-find"), sym("org-roam-node-find"));
        assert_eq!(one("a\\ b"), sym("a b"));
        assert_eq!(one("+"), sym("+"));
        assert_eq!(one("1+"), sym("1+"));
        assert_eq!(one("-"), sym("-"));
        assert_eq!(one("a#b"), sym("a#b"));
        assert_eq!(one(&"x".repeat(SYMBOL_MAX)), Sexp::Sym(1, "x".repeat(SYMBOL_MAX)));
        let (forms, errs) = read_all(&"x".repeat(SYMBOL_MAX + 1));
        assert!(forms.is_empty());
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Limit(Limit::Symbol), resume: 1 }]);
    }

    #[test]
    fn numbers_integers_and_floats() {
        assert_eq!(one("42"), Sexp::Int(1, 42));
        assert_eq!(one("-7"), Sexp::Int(1, -7));
        assert_eq!(one("+3"), Sexp::Int(1, 3));
        assert_eq!(one("5."), Sexp::Int(1, 5));
        assert_eq!(one("0.5"), Sexp::Float(1, 0.5));
        assert_eq!(one(".5"), Sexp::Float(1, 0.5));
        assert_eq!(one("-1.25"), Sexp::Float(1, -1.25));
        assert_eq!(one("1e3"), Sexp::Float(1, 1000.0));
        assert_eq!(one("2.5e-1"), Sexp::Float(1, 0.25));
        assert_eq!(one("#x1F"), Sexp::Int(1, 31));
        assert_eq!(one("#o17"), Sexp::Int(1, 15));
        assert_eq!(one("#b101"), Sexp::Int(1, 5));
        assert_eq!(one(&i64::MAX.to_string()), Sexp::Int(1, i64::MAX));
        assert_eq!(one(&i64::MIN.to_string()), Sexp::Int(1, i64::MIN));
        let (forms, errs) = read_all("(setq a 9223372036854775808)\n(setq b 1)");
        assert_eq!(forms.len(), 1);
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Limit(Limit::Number), resume: 2 }]);
        assert_eq!(float_text(1.0), "1.0");
        assert_eq!(float_text(0.5), "0.5");
    }

    #[test]
    fn quotes_function_quotes_backquotes_and_commas() {
        assert_eq!(one("'x"), Sexp::Quote(1, Box::new(sym("x"))));
        assert_eq!(one("#'x"), Sexp::Function(1, Box::new(sym("x"))));
        assert_eq!(one("`(a ,b ,@c)"), Sexp::Backquote(1, Box::new(Sexp::List(1, vec![sym("a"), Sexp::Unquote(1, Box::new(sym("b"))), Sexp::Unquote(1, Box::new(sym("c")))]))));
        assert_eq!(one("'(a b)").unquoted().items().map(<[Sexp]>::len), Some(2));
        assert_eq!(one("#'org-todo").unquoted().sym(), Some("org-todo"));
        assert_eq!(one("'(a 'b #'c)").print(80), "'(a 'b #'c)");
    }

    #[test]
    fn characters() {
        assert_eq!(one("?a"), Sexp::Char(1, 97));
        assert_eq!(one("?\\C-a"), Sexp::Char(1, 1));
        assert_eq!(one("?\\^a"), Sexp::Char(1, 1));
        assert_eq!(one("?\\C-?"), Sexp::Char(1, 127));
        assert_eq!(one("?\\M-x"), Sexp::Char(1, (1 << 27) | 120));
        assert_eq!(one("?\\s"), Sexp::Char(1, 32));
        assert_eq!(one("?\\s-a"), Sexp::Char(1, (1 << 23) | 97));
        assert_eq!(one("?\\("), Sexp::Char(1, 40));
        assert_eq!(one("?\\n"), Sexp::Char(1, 10));
        assert_eq!(one("?é"), Sexp::Char(1, 233));
        assert_eq!(one("[?\\C-c ?t]"), Sexp::Vector(1, vec![Sexp::Char(1, 3), Sexp::Char(1, 116)]));
    }

    #[test]
    fn comments_bom_crlf_and_lines() {
        let text = "\u{feff};;; init.el --- a test  -*- lexical-binding: t -*-\r\n\r\n(setq a 1) ; a comment\r\n(setq b\r\n      \"two\")\r\n";
        let (forms, errs) = read_all(text);
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(forms.len(), 2);
        assert_eq!(forms[0].1, 3);
        assert_eq!(forms[1].1, 4);
        let items = forms[1].0.items().unwrap();
        assert_eq!(items[2], Sexp::Str(5, "two".into()));
        assert_eq!(forms[1].0.line(), 4);
        // (a line count in a string, an escaped newline and a comment)
        let (forms, _) = read_all("(a \"x\ny\"\n b) ;; c\n\n(c)");
        assert_eq!(forms[1].1, 5);
        let (forms, errs) = read_all(";; only a comment\n   \n");
        assert!(forms.is_empty() && errs.is_empty());
    }

    #[test]
    fn a_read_error_skips_to_the_next_column_0_paren() {
        // a string not closed
        let text = "(setq a \"abc)\n(setq b 2)\n  (setq c 3)\n(setq d 4)\n";
        let (forms, errs) = read_all(text);
        // ((setq a "abc)\n(setq b 2) ... the string runs to the end: skipped to line 2, which reads)
        assert_eq!(errs[0], ReadErr { line: 1, kind: ReadErrKind::StringOpen, resume: 2 });
        assert_eq!(forms.iter().map(|f| f.1).collect::<Vec<_>>(), vec![2, 3, 4]);
        // a stray paren
        let text = "(setq a 1))\n(setq b 2)\n";
        let (forms, errs) = read_all(text);
        assert_eq!(forms.len(), 2);
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Unbalanced, resume: 2 }]);
        // a list not closed
        let text = "(defun foo ()\n  (interactive)\n  (bar)\n(keymap-global-set \"C-c f\" #'foo)\n";
        let (forms, errs) = read_all(text);
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Unbalanced, resume: 4 }]);
        assert_eq!(forms.len(), 1);
        assert_eq!(forms[0].0.head(), Some("keymap-global-set"));
        // nothing after it: skipped to the end
        let (forms, errs) = read_all("(a\n b\n");
        assert!(forms.is_empty());
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Unbalanced, resume: 3 }]);
    }

    #[test]
    fn nesting_is_at_most_64() {
        let ok = format!("{}x{}", "(".repeat(NEST_MAX), ")".repeat(NEST_MAX));
        assert_eq!(read_all(&ok).1, vec![]);
        let deep = format!("{}x{}\n(b)", "(".repeat(NEST_MAX + 1), ")".repeat(NEST_MAX + 1));
        let (forms, errs) = read_all(&deep);
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Limit(Limit::Nesting), resume: 2 }]);
        assert_eq!(forms.len(), 1);
        // quotes count, and a long run never goes deeper than the bound
        let quotes = format!("{}x", "'".repeat(100_000));
        assert_eq!(read_all(&quotes).1[0].kind, ReadErrKind::Limit(Limit::Nesting));
        let parens = "(".repeat(1_000_000);
        assert_eq!(read_all(&parens).1.len(), 1);
    }

    #[test]
    fn each_read_bound_gives_one_error() {
        let s = format!("(setq a \"{}\")\n(setq b \"{}\")\n(setq c 1)\n", "x".repeat(STRING_MAX + 1), "y".repeat(STRING_MAX + 1));
        let (forms, errs) = read_all(&s);
        assert_eq!(forms.len(), 1);
        assert_eq!(errs, vec![ReadErr { line: 1, kind: ReadErrKind::Limit(Limit::String), resume: 2 }]);
        let l = format!("(a {})\n(b {})\n", "x ".repeat(LIST_MAX), "y ".repeat(LIST_MAX));
        let (forms, errs) = read_all(&l);
        assert!(forms.is_empty());
        assert_eq!(errs.iter().map(|e| e.kind).collect::<Vec<_>>(), vec![ReadErrKind::Limit(Limit::List)]);
        let ok = format!("(a {})", "x ".repeat(LIST_MAX - 1));
        assert!(read_all(&ok).1.is_empty());
        let many = "(a)\n".repeat(FORMS_MAX + 5);
        let (forms, errs) = read_all(&many);
        assert_eq!(forms.len(), FORMS_MAX);
        assert_eq!(errs, vec![ReadErr { line: FORMS_MAX as u32 + 1, kind: ReadErrKind::Limit(Limit::Forms), resume: FORMS_MAX as u32 + 1 }]);
        let n = "(setq a 99999999999999999999)\n(setq b 99999999999999999999)\n";
        assert_eq!(read_all(n).1.len(), 1);
    }

    #[test]
    fn the_last_sexp_before_point() {
        let t = "(setq a 1) (setq b '(x y))  ";
        assert_eq!(last_sexp_start(t, 10), Some(0));
        assert_eq!(last_sexp_start(t, t.len()), Some(11));
        assert_eq!(&t[last_sexp_start(t, 25).unwrap()..25], "'(x y)");
        let u = "x (message \"a)b\")";
        assert_eq!(last_sexp_start(u, u.len()), Some(2));
        assert_eq!(last_sexp_start("evil-mode", 9), Some(0));
        assert_eq!(last_sexp_start("(a #'org-todo", 13), Some(3));
        assert_eq!(last_sexp_start("  ", 2), None);
        assert_eq!(read_one("(+ 1 2) rest").map(|x| x.print(40)), Some("(+ 1 2)".into()));
        assert_eq!(read_one("(a"), None);
    }

    /// A tiny generator for the fuzz tests (xorshift64*).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// The deepest nesting of a form, and whether every list, string and name keeps to its bound.
    fn bounded(x: &Sexp, depth: usize) -> bool {
        if depth > NEST_MAX {
            return false;
        }
        match x {
            Sexp::List(_, v) | Sexp::Vector(_, v) => v.len() <= LIST_MAX && v.iter().all(|y| bounded(y, depth + 1)),
            Sexp::Dotted(_, v, t) => v.len() <= LIST_MAX && v.iter().all(|y| bounded(y, depth + 1)) && bounded(t, depth + 1),
            Sexp::Str(_, s) => s.len() <= STRING_MAX + 4,
            Sexp::Sym(_, s) => s.len() <= SYMBOL_MAX + 4,
            Sexp::Quote(_, y) | Sexp::Function(_, y) | Sexp::Backquote(_, y) | Sexp::Unquote(_, y) => bounded(y, depth + 1),
            _ => true,
        }
    }

    fn check(text: &str) {
        let (forms, errs) = read_all(text);
        let lines = text.bytes().filter(|&b| b == b'\n').count() as u32 + 2;
        assert!(forms.len() <= FORMS_MAX);
        for (x, line) in &forms {
            assert!(bounded(x, 1), "{text:?}");
            assert!(*line >= 1 && *line <= lines && x.line() == *line);
        }
        for e in &errs {
            assert!(e.line >= 1 && e.line <= lines && e.resume >= e.line && e.resume <= lines, "{text:?} {e:?}");
        }
        let _ = forms.iter().map(|(x, _)| x.print(200)).count();
        let _ = last_sexp_start(text, text.len() / 2);
    }

    #[test]
    fn random_bytes_and_token_soups_never_panic_and_keep_the_bounds() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..3000 {
            let n = rng.below(400);
            let bytes: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
            check(&String::from_utf8_lossy(&bytes));
        }
        const TOKENS: &[&str] = &[
            "(", ")", "[", "]", "\"", "\\", "'", "#'", "`", ",", ",@", "?", "?\\C-", "?\\M-", ";", "\n", "\r\n", " ", ".", " . ", "a", "setq", "1",
            "-2", "1.5", ".5", "1e9", "#x1F", "#b2", "\\x41", "\\u00", "\\C-", "é", "\u{feff}", "\u{a0}", "#", "#s", "99999999999999999999", "\t",
        ];
        for _ in 0..3000 {
            let n = rng.below(300);
            let text: String = (0..n).map(|_| TOKENS[rng.below(TOKENS.len())]).collect();
            check(&text);
        }
        // (long runs of one token)
        for t in TOKENS {
            check(&t.repeat(5000));
        }
    }
}
