use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct File {
    #[expect(dead_code)]
    pub path: PathBuf,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub enum Item {
    Variable(String, Value),
    #[expect(dead_code)]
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