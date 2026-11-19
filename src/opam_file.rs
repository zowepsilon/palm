#![expect(unused)]

use std::collections::HashMap;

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
    /// {7 8 9}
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
    fn eval(self, env: &mut HashMap<String, Value>) -> Option<Value> {
        match self {
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Str(_) => Some(self),
            Value::Ident(x) => env.get(&x).cloned(),
            Value::List(values) =>
                Some(Value::List(
                    values.into_iter()
                        .filter_map(|elem| elem.eval(env).and_then(|v| v.cast_to_string()))
                        .collect()
                    )),
            Value::BinOp(op, left, right) => {
                let left = left.eval(env)?;
                let right = right.eval(env)?;

                todo!("eval_expr binop {left:?} {op} {right:?}")
            },
            Value::UnOp(op, arg) => {
                let arg = arg.eval(env)?;

                todo!("eval_expr unop {op} {arg:?}")
            },
            Value::Option(value, values) => todo!(),
            Value::Group(values) => todo!(),
        }
    }

    fn cast_to_string(self) -> Option<Value> {
        match self {
            Value::Str(_) => Some(self),
            Value::Int(i) => Some(Value::Str(format!("{i}"))),
            Value::Bool(b) => Some(Value::Str(format!("{b}"))),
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
                match &*kind {
                    "url" => url = Some((name, items)),
                    _ => (),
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