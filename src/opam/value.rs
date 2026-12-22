#![expect(unused)]

use std::{cmp::Ordering, collections::HashMap};

use clap::builder::Str;

use crate::opam::compare::compare_versions;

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
    /// <undefined>
    Undefined(Box<Value>),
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
    Option(Box<Value>, Vec<Value>), 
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

impl Value {
    fn eval(self, env: &mut HashMap<String, Value>) -> Value {
        use Value::*;

        match self {
            | Bool(_) | Int(_) | Str(_) | Undefined(_) => self,
            Ident(ref x) => env.get(x).cloned().unwrap_or(Value::Undefined(Box::new(self))),
            List(values) => {
                //Value::List(values.into_iter()
                //    .map(|elem| elem.eval(env).and_then(|v| v.cast_to_string()))
                //    .collect()
                //)
                todo!()
            },
            BinOp(op, left, right) => {
                let left = left.eval(env);
                let right = right.eval(env);

                match (&*op, left, right) {
                    // this is an opam bug: & and | are absorbed only by bools,
                    // without any conversion from other kind of values like "true"
                    // this changes the semantics for undefined values; for instance:
                    // ?(undef-var | true) is true while it should probably be false
                    // https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFilter.ml#L352
                    ("|", _, Bool(true)) => Bool(true),
                    ("|", Bool(true), _) => Bool(true),
                    ("&", _, Bool(false)) => Bool(false),
                    ("&", Bool(false), _) => Bool(false),
                    ("|" | "&", Undefined(left), Undefined(right)) => Undefined(Box::new(BinOp(op, left, right))),
                    ("|" | "&", Undefined(left), right) => Undefined(Box::new(BinOp(op, left, Box::new(right)))),
                    ("|" | "&", left, Undefined(right)) => Undefined(Box::new(BinOp(op, Box::new(left), right))),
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
                    (_, left, right) => BinOp(op, Box::new(left), Box::new(right))
                }
            },
            UnOp(op, arg) => {
                let arg = arg.eval(env);

                match (&*op, arg) {
                    ("!", Undefined(arg)) => Undefined(Box::new(UnOp(op, arg))),
                    ("!", arg) if let Some(arg) = arg.cast_to_bool() => Bool(!arg),
                    // probably an opam bug, but we need to reproduce it
                    ("?", Undefined(_)) => Bool(false),
                    ("?", _) => Bool(true),
                    (_, arg) => UnOp(op, Box::new(arg))

                }
            },
            Option(value, values) => todo!(),
            Group(values) => todo!(),
        }
    }

    fn cast_to_string(&self) -> Option<String> {
        match self {
            Value::Str(s) => Some(s.clone()),
            Value::Int(i) => Some(format!("{i}")),
            Value::Bool(b) => Some(format!("{b}")),
            Value::Undefined(_) => Some(String::new()),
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

    fn cast_to_bool(&self) -> Option<bool> {
        todo!()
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