//! Parser for findlib's `META` files.
//!
//! Reference: <http://projects.camlcity.org/projects/dl/findlib-1.9.6/doc/ref-html/r759.html>

use std::{collections::HashMap, iter::Peekable, str::Chars};

use thiserror::Error;

/// The contents of a `META` file, or of a `package "..." ( ... )` block.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Meta {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// archive(native, -mt) = "foo.cmxa"
    Variable {
        name: String,
        predicates: Vec<Predicate>,
        op: AssignOp,
        value: String,
    },
    /// package "foo" ( ... )
    Package {
        name: String,
        meta: Meta,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Predicate {
    /// native
    On(String),
    /// -native
    Off(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssignOp {
    /// =
    Set,
    /// +=
    Append,
}

/// Every package of a `META` file, by full name (`elpi`, `elpi.trace`, `elpi.trace.atd`).
pub type Packages = Vec<(String, Variables)>;

/// The definitions of each variable of a package, in file order.
pub type Variables = HashMap<String, Vec<Definition>>;

/// One `=` or `+=` line of a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    predicates: Vec<Predicate>,
    op: AssignOp,
    value: String,
}

impl Definition {
    fn applies(&self, active: &[&str]) -> bool {
        self.predicates.iter().all(|predicate| match predicate {
            Predicate::On(name) => active.contains(&name.as_str()),
            Predicate::Off(name) => !active.contains(&name.as_str()),
        })
    }
}

/// Computes the value of a variable, given the active predicates (`byte`, `native`...).
/// It is empty if no definition applies.
pub fn evaluate(definitions: &[Definition], active: &[&str]) -> String {
    let applicable = || definitions.iter().filter(|def| def.applies(active));

    // the `=` with the most predicates wins, then the first one in the file
    // (`max_by_key` returns the last maximum, hence the `rev`)
    let base = applicable()
        .filter(|def| def.op == AssignOp::Set)
        .rev()
        .max_by_key(|def| def.predicates.len());

    let additions = applicable().filter(|def| def.op == AssignOp::Append);

    base.into_iter()
        .chain(additions)
        .map(|def| def.value.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

// TODO: report the position and what was expected
#[derive(Debug, Clone, Copy, Error)]
#[error("syntax error in META file")]
pub struct MetaParseError;

type Result<T> = std::result::Result<T, MetaParseError>;

/// Parses a `META` file.
/// `name` is the name of its main package, which is not written in the file.
pub fn parse(name: &str, source: &str) -> Result<Packages> {
    let tokens = lex(source)?;
    let mut parser = Parser { tokens: tokens.into_iter().peekable() };

    let meta = parser.meta()?;

    // `meta` also stops at a `)`, which must not happen at the top level
    if parser.tokens.next().is_some() {
        return Err(MetaParseError);
    }

    let mut packages = Packages::new();
    meta.flatten_into(name.to_owned(), &mut packages);

    Ok(packages)
}

impl Meta {
    fn flatten_into(self, package: String, packages: &mut Packages) {
        let mut variables = Variables::new();

        let mut subpackages = Vec::new();
        for entry in self.entries {
            match entry {
                Entry::Variable { name, predicates, op, value } =>
                    variables.entry(name).or_default().push(Definition { predicates, op, value }),
                Entry::Package { name, meta } =>
                    meta.flatten_into(format!("{package}.{name}"), &mut subpackages),
            }
        }
        packages.push((package, variables));
        packages.append(&mut subpackages);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Name(String),
    Str(String),
    LParen,
    RParen,
    Comma,
    Minus,
    Equal,
    PlusEqual,
}

fn lex(source: &str) -> Result<Vec<Token>> {
    let mut chars = source.chars().peekable();
    let mut tokens = Vec::new();

    while let Some(c) = chars.next() {
        let token = match c {
            c if c.is_ascii_whitespace() => continue,
            '#' => {
                chars.by_ref().find(|&c| c == '\n');
                continue;
            },
            '(' => Token::LParen,
            ')' => Token::RParen,
            ',' => Token::Comma,
            '-' => Token::Minus,
            '=' => Token::Equal,
            '+' if chars.next() == Some('=') => Token::PlusEqual,
            '"' => Token::Str(lex_string(&mut chars)?),
            c if is_name_char(c) => {
                let mut name = String::from(c);
                while let Some(c) = chars.next_if(|&c| is_name_char(c)) {
                    name.push(c);
                }
                Token::Name(name)
            },
            _ => return Err(MetaParseError),
        };

        tokens.push(token);
    }

    Ok(tokens)
}

/// Lexes the rest of a string, after its opening quote.
fn lex_string(chars: &mut Peekable<Chars>) -> Result<String> {
    let mut string = String::new();

    loop {
        match chars.next().ok_or(MetaParseError)? {
            '"' => return Ok(string),
            '\\' => string.push(chars.next().ok_or(MetaParseError)?),
            c => string.push(c),
        }
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

struct Parser {
    tokens: Peekable<std::vec::IntoIter<Token>>,
}

impl Parser {
    /// entry*
    fn meta(&mut self) -> Result<Meta> {
        let mut entries = Vec::new();

        while let Some(Token::Name(name)) = self.tokens.next_if(|t| matches!(t, Token::Name(_))) {
            entries.push(
                if name == "package" { self.package()? }
                else { self.variable(name)? }
            );
        }

        Ok(Meta { entries })
    }

    /// "package" . string '(' entry* ')'
    fn package(&mut self) -> Result<Entry> {
        let name = self.string()?;
        self.expect(Token::LParen)?;
        let meta = self.meta()?;
        self.expect(Token::RParen)?;

        Ok(Entry::Package { name, meta })
    }

    /// name . [ '(' predicate { ',' predicate } ')' ] ( '=' | '+=' ) string
    fn variable(&mut self, name: String) -> Result<Entry> {
        let mut predicates = Vec::new();

        if self.eat(Token::LParen) {
            predicates.push(self.predicate()?);
            while self.eat(Token::Comma) {
                predicates.push(self.predicate()?);
            }
            self.expect(Token::RParen)?;
        }

        let op = match self.tokens.next() {
            Some(Token::Equal) => AssignOp::Set,
            Some(Token::PlusEqual) => AssignOp::Append,
            _ => return Err(MetaParseError),
        };

        let value = self.string()?;

        Ok(Entry::Variable { name, predicates, op, value })
    }

    /// [ '-' ] name
    fn predicate(&mut self) -> Result<Predicate> {
        let off = self.eat(Token::Minus);

        match self.tokens.next() {
            Some(Token::Name(name)) if off => Ok(Predicate::Off(name)),
            Some(Token::Name(name)) => Ok(Predicate::On(name)),
            _ => Err(MetaParseError),
        }
    }

    fn string(&mut self) -> Result<String> {
        match self.tokens.next() {
            Some(Token::Str(string)) => Ok(string),
            _ => Err(MetaParseError),
        }
    }

    /// Consumes the next token if it is `token`.
    fn eat(&mut self, token: Token) -> bool {
        self.tokens.next_if_eq(&token).is_some()
    }

    fn expect(&mut self, token: Token) -> Result<()> {
        if self.eat(token) { Ok(()) } else { Err(MetaParseError) }
    }
}
