use std::{cmp::Ordering, fmt::Debug};

enum Token {
    Str(String),
    Int(String)
}

impl Token {
    fn cmp(&self, other: &Self) -> Ordering {
        use Token::*;
        match (self, other) {
            (Int(x), Int(y)) => {
                let x = x.trim_start_matches('0');
                let y = y.trim_start_matches('0');
                x.len().cmp(&y.len()).then_with(|| x.cmp(y))
            },
            (Str(x), Str(y)) => {
                let mut x = x.chars();
                let mut y = y.chars();

                loop {match (x.next(), y.next()) {
                    | (None, None) => return Ordering::Equal,
                    | (Some('~'), Some('~')) => (),
                    | (Some('~'), _) => return Ordering::Less,
                    | (_, Some('~')) => return Ordering::Greater,
                    | (Some(_), None) => return Ordering::Greater,
                    | (None, Some(_)) => return Ordering::Less,
                    | (Some(c), Some(d)) => {
                        match (c.is_ascii_alphabetic(), d.is_ascii_alphabetic()) {
                            (false, false) => {
                                let cmp = Ord::cmp(&c, &d);
                                if cmp != Ordering::Equal {
                                    return cmp;
                                }
                            },
                            (true, true) => {
                                let cmp = Ord::cmp(&c, &d);
                                if cmp != Ordering::Equal {
                                    return cmp;
                                }
                            },
                            (true, false) => return Ordering::Less,
                            (false, true) => return Ordering::Greater
                        }
                    }
                }}
            },
            _ => unreachable!("lexer did not lex properly")
        }
    }

    fn empty_like(&self) -> Token {
        match self {
            Token::Str(_) => Token::Str(String::new()),
            Token::Int(_) => Token::Int(String::new()),
        }
    }
}

fn lex(x: &str) -> Vec<Token> {
    let mut tokens = vec![];
    let mut num = false;
    let mut current = String::new();

    for c in x.chars() {
        if num {
            match c {
                '0'..='9' => current.push(c),
                _ => {
                    tokens.push(Token::Int(current));
                    current = String::new();
                    current.push(c);
                    num = false;
                }
            }
        } else {
            match c {
                '0'..='9' => {
                    tokens.push(Token::Str(current));
                    current = String::new();
                    current.push(c);
                    num = true;
                },
                _ => current.push(c),
            }
        }
    }

    if num {
        tokens.push(Token::Int(current));
    } else {
        tokens.push(Token::Str(current));
    }

    tokens
}

fn compare_parts(x: &str, y: &str) -> Ordering {
    let x = lex(x);
    let y = lex(y);

    let mut x = x.iter();
    let mut y = y.iter();

    loop {match (x.next(), y.next()) {
        (None, None) => return Ordering::Equal,
        (None, Some(y)) => {
            match y.empty_like().cmp(y) {
                Ordering::Equal => (),
                o => return o,
            }
        },
        (Some(x), None) => {
            match x.cmp(&x.empty_like()) {
                Ordering::Equal => (),
                o => return o,
            }
        },
        (Some(x), Some(y)) => {
            match x.cmp(y) {
                Ordering::Equal => (),
                o => return o,
            }
        }
    }}
}

#[derive(Clone)]
pub struct OpamVersion(pub String);

impl Ord for OpamVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let (self_head, self_tail) = self.0.rsplit_once('-').unwrap_or((&self.0, ""));
        let (other_head, other_tail) = other.0.rsplit_once('-').unwrap_or((&other.0, ""));

        match compare_parts(self_head, other_head) {
            Ordering::Equal => compare_parts(self_tail, other_tail),
            o => o
        }
    }
}

impl PartialEq for OpamVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for OpamVersion {}

impl PartialOrd for OpamVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Debug for OpamVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}