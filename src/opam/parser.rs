//! Parser for `opam` files.
//!
//! Reference: <https://github.com/ocaml/opam-file-format/tree/2.2.0/src>

use std::{fs, io, iter::Peekable, path::PathBuf};

use eros::IntoUnion;
use thiserror::Error;

use crate::opam::ast::{File, Item, Value};

// TODO: report the position and what was expected
#[derive(Debug, Clone, Copy, Error)]
#[error("syntax error in opam file")]
pub struct OpamParseError;

type Result<T> = std::result::Result<T, OpamParseError>;

pub fn parse(path: PathBuf) -> eros::Result<File, (OpamParseError, io::Error)> {
    let source = fs::read_to_string(&path).union()?;
    let tokens = lex(&source).union()?;
    let mut parser = Parser { tokens: tokens.into_iter().peekable() };

    let mut items = Vec::new();
    while parser.tokens.peek().is_some() {
        items.push(parser.item().union()?);
    }

    Ok(File { path, items })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Str(String),
    Int(i64),
    Bool(bool),
    /// = != < <= > >=
    RelOp(&'static str),
    /// += =+ =+= := =:
    EnvOp(&'static str),
    /// ! ?
    PrefixOp(&'static str),
    And,
    Or,
    Colon,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
}

/// Longest first.
static SYMBOLS: &[(&str, Token)] = &[
    ("=+=", Token::EnvOp("=+=")),
    ("=+", Token::EnvOp("=+")),
    ("=:", Token::EnvOp("=:")),
    ("+=", Token::EnvOp("+=")),
    (":=", Token::EnvOp(":=")),
    ("!=", Token::RelOp("!=")),
    ("<=", Token::RelOp("<=")),
    (">=", Token::RelOp(">=")),
    ("=", Token::RelOp("=")),
    ("<", Token::RelOp("<")),
    (">", Token::RelOp(">")),
    // legacy alias
    ("~", Token::RelOp(">=")),
    ("!", Token::PrefixOp("!")),
    ("?", Token::PrefixOp("?")),
    ("&", Token::And),
    ("|", Token::Or),
    (":", Token::Colon),
    ("(", Token::LParen),
    (")", Token::RParen),
    ("[", Token::LBracket),
    ("]", Token::RBracket),
    ("{", Token::LBrace),
    ("}", Token::RBrace),
];

fn lex(source: &str) -> Result<Vec<Token>> {
    let mut rest = source;
    let mut tokens = Vec::new();

    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);

        if rest.is_empty() {
            return Ok(tokens);
        } else if rest.starts_with('#') {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
        } else if let Some(after) = rest.strip_prefix("(*") {
            rest = skip_comment(after)?;
        } else if let Some(delimiter) = ["\"\"\"", "\""].into_iter().find(|d| rest.starts_with(d)) {
            let (string, after) = lex_string(&rest[delimiter.len()..], delimiter)?;
            tokens.push(Token::Str(string));
            rest = after;
        } else if let Some((token, after)) = lex_word(rest)? {
            tokens.push(token);
            rest = after;
        } else {
            let (symbol, token) = SYMBOLS
                .iter()
                .find(|(symbol, _)| rest.starts_with(symbol))
                .ok_or(OpamParseError)?;
            tokens.push(token.clone());
            rest = &rest[symbol.len()..];
        }
    }
}

/// Skips the rest of a comment, after its opening `(*`. Comments can be nested.
fn skip_comment(mut rest: &str) -> Result<&str> {
    let mut depth = 1;

    while depth > 0 {
        rest = &rest[rest.find(['(', '*']).ok_or(OpamParseError)?..];

        if let Some(after) = rest.strip_prefix("(*") {
            depth += 1;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("*)") {
            depth -= 1;
            rest = after;
        } else {
            rest = &rest[1..];
        }
    }

    Ok(rest)
}

/// Lexes the rest of a string, after its opening quotes.
fn lex_string<'a>(mut rest: &'a str, delimiter: &str) -> Result<(String, &'a str)> {
    // `\123` and `\xFF` are bytes, not characters
    let mut bytes = Vec::new();

    loop {
        if let Some(after) = rest.strip_prefix(delimiter) {
            return Ok((String::from_utf8(bytes).map_err(|_| OpamParseError)?, after));
        } else if let Some(after) = rest.strip_prefix("\r\n") {
            bytes.push(b'\n');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('\\') {
            let (byte, after) = lex_escape(after)?;
            bytes.extend(byte);
            rest = after;
        } else {
            let c = rest.chars().next().ok_or(OpamParseError)?;
            bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            rest = &rest[c.len_utf8()..];
        }
    }
}

/// Lexes the rest of an escape sequence, after its `\`.
fn lex_escape(rest: &str) -> Result<(Option<u8>, &str)> {
    // an escaped newline is ignored, with the indentation of the next line
    if let Some(after) = rest.strip_prefix("\r\n").or(rest.strip_prefix('\n')) {
        return Ok((None, after.trim_start_matches([' ', '\t'])));
    }

    let (byte, len) = match rest.bytes().next().ok_or(OpamParseError)? {
        b'n' => (b'\n', 1),
        b'r' => (b'\r', 1),
        b't' => (b'\t', 1),
        b'b' => (0x08, 1),
        c @ (b'\\' | b'"' | b'\'' | b' ') => (c, 1),
        b'x' => (escape_code(rest, 1..3, 16)?, 3),
        b'0'..=b'9' => (escape_code(rest, 0..3, 10)?, 3),
        _ => return Err(OpamParseError),
    };

    Ok((Some(byte), &rest[len..]))
}

fn escape_code(rest: &str, range: std::ops::Range<usize>, radix: u32) -> Result<u8> {
    rest.get(range)
        .filter(|code| code.chars().all(|c| c.is_digit(radix)))
        .and_then(|code| u8::from_str_radix(code, radix).ok())
        .ok_or(OpamParseError)
}

/// Lexes an identifier, a boolean or an integer.
fn lex_word(rest: &str) -> Result<Option<(Token, &str)>> {
    let ident = ident_len(rest);

    let sign = rest.starts_with('-') as usize;
    let digits = prefix_len(&rest[sign..], |c| c.is_ascii_digit() || c == '_');
    let int = if digits > 0 { sign + digits } else { 0 };

    // identifiers can start with a digit: `4you`
    let len = ident.max(int);
    let (word, after) = rest.split_at(len);

    let token = match word {
        "" => return Ok(None),
        "true" => Token::Bool(true),
        "false" => Token::Bool(false),
        _ if ident > int => Token::Ident(word.to_owned()),
        _ => Token::Int(word.replace('_', "").parse().map_err(|_| OpamParseError)?),
    };

    Ok(Some((token, after)))
}

/// (id | '_') { '+' (id | '_') } [ ':' id ], 0 if there is none.
///
/// `pkg:var` is a single identifier, but not the start of `depends: [`
fn ident_len(rest: &str) -> usize {
    let name_len = |s: &str| match id_len(s) {
        0 => s.starts_with('_') as usize,
        len => len,
    };

    let mut len = name_len(rest);
    if len == 0 {
        return 0;
    }

    while let Some(after) = rest[len..].strip_prefix('+') && name_len(after) > 0 {
        len += 1 + name_len(after);
    }
    if let Some(after) = rest[len..].strip_prefix(':') && id_len(after) > 0 {
        len += 1 + id_len(after);
    }

    len
}

/// Letters, digits, `_` and `-`, with at least one letter.
fn id_len(s: &str) -> usize {
    let len = prefix_len(s, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-');

    if s[..len].contains(|c: char| c.is_ascii_alphabetic()) { len } else { 0 }
}

fn prefix_len(s: &str, predicate: impl Fn(char) -> bool) -> usize {
    s.find(|c| !predicate(c)).unwrap_or(s.len())
}

struct Parser {
    tokens: Peekable<std::vec::IntoIter<Token>>,
}

impl Parser {
    /// ident ':' value | ident [ string ] '{' item* '}'
    fn item(&mut self) -> Result<Item> {
        let Some(Token::Ident(kind)) = self.tokens.next() else {
            return Err(OpamParseError);
        };

        if self.eat(Token::Colon) {
            return Ok(Item::Variable(kind, self.value()?));
        }

        let name = match self.tokens.next_if(|t| matches!(t, Token::Str(_))) {
            Some(Token::Str(name)) => Some(name),
            _ => None,
        };

        self.expect(Token::LBrace)?;
        let mut items = Vec::new();
        while !self.eat(Token::RBrace) {
            items.push(self.item()?);
        }

        Ok(Item::Section { kind, name, items })
    }

    /// and { '|' and }
    fn value(&mut self) -> Result<Value> {
        let mut left = self.and()?;
        while self.eat(Token::Or) {
            left = bin_op("|", left, self.and()?);
        }

        Ok(left)
    }

    /// prefix { '&' prefix }
    fn and(&mut self) -> Result<Value> {
        let mut left = self.prefix()?;
        while self.eat(Token::And) {
            left = bin_op("&", left, self.prefix()?);
        }

        Ok(left)
    }

    /// ( '!' | '?' ) prefix | postfix
    fn prefix(&mut self) -> Result<Value> {
        match self.tokens.next_if(|t| matches!(t, Token::PrefixOp(_))) {
            Some(Token::PrefixOp(op)) => Ok(Value::UnOp(op.to_owned(), Box::new(self.prefix()?))),
            _ => self.postfix(),
        }
    }

    /// primary { '{' value* '}' }
    fn postfix(&mut self) -> Result<Value> {
        let mut value = self.primary()?;
        while self.eat(Token::LBrace) {
            let options = Value::Group(self.values_until(Token::RBrace)?);
            value = Value::Option(Box::new(value), Box::new(options));
        }

        Ok(value)
    }

    /// '(' value* ')' | '[' value* ']' | relop atom | atom [ ( relop | envop ) atom ]
    fn primary(&mut self) -> Result<Value> {
        if self.eat(Token::LParen) {
            return Ok(Value::Group(self.values_until(Token::RParen)?));
        }
        if self.eat(Token::LBracket) {
            return Ok(Value::List(self.values_until(Token::RBracket)?));
        }
        if let Some(Token::RelOp(op)) = self.tokens.next_if(|t| matches!(t, Token::RelOp(_))) {
            return Ok(Value::UnOp(op.to_owned(), Box::new(self.atom()?)));
        }

        let left = self.atom()?;
        match self.tokens.next_if(|t| matches!(t, Token::RelOp(_) | Token::EnvOp(_))) {
            Some(Token::RelOp(op) | Token::EnvOp(op)) => Ok(bin_op(op, left, self.atom()?)),
            _ => Ok(left),
        }
    }

    fn atom(&mut self) -> Result<Value> {
        match self.tokens.next() {
            Some(Token::Ident(ident)) => Ok(Value::Ident(ident)),
            Some(Token::Str(string)) => Ok(Value::Str(string)),
            Some(Token::Int(int)) => Ok(Value::Int(int)),
            Some(Token::Bool(bool)) => Ok(Value::Bool(bool)),
            _ => Err(OpamParseError),
        }
    }

    fn values_until(&mut self, end: Token) -> Result<Vec<Value>> {
        let mut values = Vec::new();
        while !self.eat(end.clone()) {
            values.push(self.value()?);
        }

        Ok(values)
    }

    /// Consumes the next token if it is `token`.
    fn eat(&mut self, token: Token) -> bool {
        self.tokens.next_if_eq(&token).is_some()
    }

    fn expect(&mut self, token: Token) -> Result<()> {
        if self.eat(token) { Ok(()) } else { Err(OpamParseError) }
    }
}

fn bin_op(op: &str, left: Value, right: Value) -> Value {
    Value::BinOp(op.to_owned(), Box::new(left), Box::new(right))
}
