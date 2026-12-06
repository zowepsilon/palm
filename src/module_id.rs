use std::fmt::{self, write};

use crate::utils;

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(Vec<String>);

impl ModuleId {
    pub fn root(package: &str) -> Self {
        ModuleId(vec![utils::ocaml_capitalize(package)])
    }

    pub fn child(&self, name: &str) -> Self {
        let mut segments = self.0.clone();
        segments.push(utils::ocaml_capitalize(name));
        ModuleId(segments)
    }

    pub fn parent(&self) -> Option<Self> {
        match self.0.len() {
            1 => None,
            n => Some(ModuleId(self.0[..n - 1].to_vec())),
        }
    }

    pub fn ancestors(&self) -> impl Iterator<Item = ModuleId> {
        (1..self.0.len()).map(|n| ModuleId(self.0[..n].to_vec()))
    }

    pub fn depth(&self) -> usize {
        self.0.len() - 1
    }

    pub fn name(&self) -> &str {
        self.0.last().unwrap()
    }

    pub fn mangled(&self) -> String {
        self.0.join("__")
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("."))
    }
}

impl fmt::Debug for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}