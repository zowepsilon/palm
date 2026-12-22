#![expect(unused)]

use std::{cmp::Ordering, collections::HashMap};

use clap::builder::Str;

use crate::opam::compare::compare_versions;
use crate::opam::interpolation::{interpolate, resolve};

#[derive(Debug)]
pub struct File {
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub enum Item {
    Variable(String, Value),
    Section {
        kind: String,
        name: Option<String>,
        items: Vec<Item>,
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    /// An undefined value
    Undefined(Option<Box<Value>>),
    /// true, false
    Bool(bool), 
    /// 67_000_670, -42
    Int(i64), 
    /// "windows"
    Str(String), 
    /// os-family != "windows"
    BinOp(String, Box<Value>, Box<Value>), 
    /// >= "6.7.0"
    UnOp(String, Box<Value>), 
    /// "notty" {>= "0.2.3"}
    Option(Box<Value>, Box<Value>), 
    /// dev, with-test
    Ident(String), 
    /// [1 2 3]
    List(Vec<Value>), 
    /// (7 8 9)
    Group(Vec<Value>),
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl<'a> From<&'a str> for Value {
    fn from(s: &'a str) -> Self {
        Value::Str(s.to_string())
    }
}

impl From<i64> for Value {
    fn from(i: i64) -> Self {
        Value::Int(i)
    }
}

impl<T: Into<Value>, const N: usize> From<[T; N]> for Value {
    fn from(vals: [T; N]) -> Self {
        Value::List(vals.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(vals: Vec<T>) -> Self {
        Value::List(vals.into_iter().map(Into::into).collect())
    }
}

/// How the elements of a group (or of the top-level list) of a package formula are joined
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join { And, Or }

impl Join {
    fn op(self) -> &'static str {
        match self {
            Join::And => "&",
            Join::Or => "|",
        }
    }
}

/// Evaluation context: the meaning of `&`, `|` and groups depends on the field
/// <https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFormat.ml>
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctx {
    /// boolean expression: `available`, `{ ... }` of commands and arguments;
    /// `&` and `|` are logical operators, groups are mere parentheses
    Filter,
    /// package formula: `depends`, `depopts`, `conflicts`;
    /// `&` and `|` combine packages, groups are joined with the given operator
    Formula(Join),
    /// `{ ... }` after a package in a formula; mixes filters (reduced to bools)
    /// and version constraints (kept), groups are joined with `&`
    Constraints,
}

impl Value {
    const EMPTY: Value = Value::Group(Vec::new());

    fn eval(self, env: &mut HashMap<String, Value>, partial: bool, ctx: Ctx) -> Value {
        use Value::*;

        match self {
            | Bool(_) | Int(_) | Undefined(_) => self,
            Str(s) => interpolate(&s, env, partial),
            Ident(ref x) => resolve(x, env, partial)
                .unwrap_or(
                    Value::Undefined(
                        partial.then(|| Box::new(self))
                    )
                ),
            // the top-level list of a formula is joined like a group
            List(values) if matches!(ctx, Ctx::Formula(_)) => Group(values).eval(env, partial, ctx),
            List(values) => List(
                values
                .into_iter()
                .map(|value| value.eval(env, partial, ctx))
                .filter(|value| !matches!(value, Group(g) if g.is_empty()))
                .collect()
            ),
            BinOp(op, left, right) if matches!(ctx, Ctx::Formula(_)) && (op == "&" || op == "|") => {
                let left = left.eval(env, partial, ctx);
                let right = right.eval(env, partial, ctx);

                // removed packages vanish: `Empty | x` is `x`
                match (left, right) {
                    (Group(empty), other) | (other, Group(empty)) if empty.is_empty() => other,
                    (left, right) => BinOp(op, Box::new(left), Box::new(right)),
                }
            },
            BinOp(op, left, right) if ctx == Ctx::Constraints && (op == "&" || op == "|") => {
                let left = left.eval(env, partial, ctx);
                let right = right.eval(env, partial, ctx);
                let absorb = op == "|";

                // https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFormula.ml (partial_eval)
                match (left.constraint_as_bool(), right.constraint_as_bool(), left, right) {
                    (Some(b), _, _, _) | (_, Some(b), _, _) if b == absorb => Bool(absorb),
                    (Some(_), _, _, other) | (_, Some(_), other, _) => other,
                    (_, _, Undefined(Some(left)), Undefined(Some(right))) => Undefined(Some(Box::new(BinOp(op, left, right)))),
                    (_, _, Undefined(Some(left)), right) => Undefined(Some(Box::new(BinOp(op, left, Box::new(right))))),
                    (_, _, left, Undefined(Some(right))) => Undefined(Some(Box::new(BinOp(op, Box::new(left), right)))),
                    (_, _, left, right) => BinOp(op, Box::new(left), Box::new(right)),
                }
            },
            BinOp(op, left, right) => {
                let left = left.eval(env, partial, Ctx::Filter);
                let right = right.eval(env, partial, Ctx::Filter);

                match (&*op, left, right) {
                    // this is an opam bug: & and | are absorbed only by bools,
                    // without any conversion from other kind of values like "true"
                    // this changes the semantics for undefined values; for instance:
                    // ?(undef-var | "true") is false while it should probably be true
                    // https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFilter.ml#L352
                    ("|", _, Bool(true)) => Bool(true),
                    ("|", Bool(true), _) => Bool(true),
                    ("&", _, Bool(false)) => Bool(false),
                    ("&", Bool(false), _) => Bool(false),
                    (_, Undefined(None), _) => Undefined(None),
                    (_, _, Undefined(None)) => Undefined(None),
                    ("|" | "&" | "=" | "!=" | "<" | ">" | "<=" | ">=", Undefined(Some(left)), Undefined(Some(right)))
                        => Undefined(Some(Box::new(BinOp(op, left, right)))),
                    ("|" | "&" | "=" | "!=" | "<" | ">" | "<=" | ">=", Undefined(Some(left)), right)
                        => Undefined(Some(Box::new(BinOp(op, left, Box::new(right))))),
                    ("|" | "&" | "=" | "!=" | "<" | ">" | "<=" | ">=" , left, Undefined(Some(right)))
                        => Undefined(Some(Box::new(BinOp(op, Box::new(left), right)))),
                    ("|", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_bool(), right.cast_to_bool())
                        => Bool(left || right),
                    ("&", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_bool(), right.cast_to_bool())
                        => Bool(left && right),
                    ("=", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) == Ordering::Equal),
                    ("!=", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) != Ordering::Equal),
                    ("<", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) == Ordering::Less),
                    (">", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) == Ordering::Greater),
                    ("<=", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) != Ordering::Greater),
                    (">=", left, right)
                        if let (Some(left), Some(right)) = (left.cast_to_string(), right.cast_to_string())
                        => Bool(compare_versions(&left, &right) != Ordering::Less),
                    (_, left, right) if partial => Undefined(Some(Box::new(BinOp(op, Box::new(left), Box::new(right))))),
                    (_, _, _) => Undefined(None)
                }
            },
            // opam pushes `!` down to the leaves of the constraints at parse time
            // https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFormat.ml#L412
            UnOp(ref op, ref arg) if ctx == Ctx::Constraints && op == "!" && let Some(negated) = arg.try_negate()
                => negated.eval(env, partial, ctx),
            UnOp(op, arg) => {
                let arg = arg.eval(env, partial, Ctx::Filter);

                match (&*op, arg) {
                    ("!", Undefined(Some(arg))) => Undefined(Some(Box::new(UnOp(op, arg)))),
                    ("!", Undefined(None)) => Undefined(None),
                    ("!", arg) if let Some(arg) = arg.cast_to_bool() => Bool(!arg),
                    // probably an opam bug, but we need to reproduce it:
                    // partial evaluation doesn't wait to the expression
                    // to be fully resolved before applying `?`
                    ("?", Undefined(_)) => Bool(false),
                    ("?", _) => Bool(true),
                    ("!", arg) if !partial => Undefined(None),
                    ("!", arg) => Undefined(Some(Box::new(UnOp(op, Box::new(arg))))),
                    // version constraint with an undefined operand:
                    // opam drops the constraint but keeps the package
                    (_, Undefined(None)) if ctx == Ctx::Constraints => Bool(true),
                    (_, Undefined(Some(arg))) if ctx == Ctx::Constraints => UnOp(op, arg),
                    (_, arg) => UnOp(op, Box::new(arg))
                }
            },
            Option(package, constraints) => {
                let package = package.eval(env, partial, ctx);
                let constraints_ctx = if let Ctx::Formula(_) = ctx { Ctx::Constraints } else { Ctx::Filter };

                match constraints.eval(env, partial, constraints_ctx) {
                    Undefined(Some(residual)) => Option(Box::new(package), residual),
                    constraints => match constraints.constraint_as_bool() {
                        Some(true) => package,
                        Some(false) => Self::EMPTY,
                        None => Option(Box::new(package), Box::new(constraints)),
                    },
                }
            },
            // in filters, groups are mere parentheses
            Group(mut values) if ctx == Ctx::Filter => match values.len() {
                0 => Bool(true),
                1 => values.pop().unwrap().eval(env, partial, ctx),
                _ => panic!("expected a single filter expression, got {values:?}"),
            },
            // `(e1 ... en)` is `e1 op ... op en`
            Group(values) => {
                let (op, empty) = match ctx {
                    Ctx::Formula(join) => (join.op(), Self::EMPTY),
                    _ => ("&", Bool(true)),
                };

                values
                    .into_iter()
                    .reduce(|acc, v| BinOp(op.to_string(), Box::new(acc), Box::new(v)))
                    .map_or(empty, |joined| joined.eval(env, partial, ctx))
            },
        }
    }

    /// In the `{ ... }` of a package: version constraints and partial residuals
    /// are kept, anything else is a filter, false if undefined or non-bool
    fn constraint_as_bool(&self) -> Option<bool> {
        match self {
            Value::UnOp(..) | Value::BinOp(..) | Value::Undefined(Some(_)) => None,
            value => Some(value.cast_to_bool().unwrap_or(false)),
        }
    }

    /// Negation of version constraints, pushed down to the leaves:
    /// `&` and `|` are swapped, relops inverted, filters get a `!`.
    /// `None` if `self` is a filter, whose negation is a regular `!`
    fn try_negate(&self) -> Option<Value> {
        use Value::*;

        let negate = |value: &Value| value
            .try_negate()
            .unwrap_or_else(|| UnOp("!".to_string(), Box::new(value.clone())));

        match self {
            BinOp(op, left, right) if op == "&" || op == "|" => Some(BinOp(
                (if op == "&" { "|" } else { "&" }).to_string(),
                Box::new(negate(left)),
                Box::new(negate(right)),
            )),
            // constraints of a group are joined with `&`
            Group(values) => Some(
                values
                    .iter()
                    .map(negate)
                    .reduce(|acc, v| BinOp("|".to_string(), Box::new(acc), Box::new(v)))
                    .unwrap_or(Group(Vec::new()))
            ),
            UnOp(op, arg) if op == "!" => Some((**arg).clone()),
            UnOp(op, arg) => {
                let negated = match &**op {
                    "=" => "!=",
                    "!=" => "=",
                    "<" => ">=",
                    ">=" => "<",
                    ">" => "<=",
                    "<=" => ">",
                    _ => return None,
                };

                Some(UnOp(negated.to_string(), arg.clone()))
            },
            _ => None,
        }
    }

    pub(super) fn cast_to_string(&self) -> Option<String> {
        match self {
            Value::Str(s) => Some(s.clone()),
            Value::Int(i) => Some(format!("{i}")),
            Value::Bool(b) => Some(format!("{b}")),
            Value::Undefined(None) => Some(String::new()),
            Value::List(items) => Some(
                items
                .into_iter()
                .map(|v| v.cast_to_string())
                .collect::<Option<Vec<String>>>()?
                .join(" ")
            ),
            _ => None,
        }
    }

    pub(super) fn cast_to_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Str(s) if &*s == "true" => Some(true),
            Value::Str(s) if &*s == "false" => Some(false),
            Value::Undefined(None) => Some(false),
            _ => None,
        }
    }
}


fn process_opam_file(env: &mut HashMap<String, Value>, file: File) {    
    let (mut opam_version, mut build, mut depends, mut url) = (None, None, None, None);

    for item in file.items {
        match item {
            Item::Variable(key, value) =>
                match &*key {
                    "opam-version" => opam_version = Some(value),
                    "build" => build = Some(value),
                    "depends" => depends = Some(value),
                    "name" if let Value::Str(_) = &value =>{
                        env.insert("name".to_string(), value);
                    },
                    _ => (),
                },
            Item::Section { kind, name, items } =>
                if kind == "url" {
                    url = Some((name, items));
                },
        }
    }

    match opam_version {
        Some(Value::Str(v)) if let "2.0" = &*v => (),
        Some(ver) => panic!("unknown opam version {ver:?}"),
        None => panic!("unknown opam version"),
    }

    let _ = depends;
    let _ = url;

    todo!("process_opam_file {build:?}")
}

fn test_opam_stuff() {
    use Item::*;
    use Value::*;

    let ascend_sample = vec![
        Variable("opam-version".into(), "2.0".into()),
        Variable("name".into(), "ascend".into()),
        Variable("build".into(), vec![
            "dune".into(),
            "build".into(),
            "-p".into(),
            Ident("name".to_string()),
            "-j".into(),
            Ident("jobs".to_string()),
            "@install".into()
        ].into()),

    ];
    let ascend_sample = File { items: ascend_sample };

    let mut env = HashMap::from_iter([
        ("opam-version", "2.6.1".into()),
        ("jobs", 15.into()),
        ("make", "make".into()),
        ("arch", "x86_64".into()),
        ("os", "linux".into()),
        ("os-distribution", "linux".into()),
        ("os-family", "archlinux".into()),
        ("os-version", "7.2.9-arch1-1".into()),
    ].into_iter().map(|(k, v)| (k.to_string(), v)));

    process_opam_file(&mut env, ascend_sample);
}