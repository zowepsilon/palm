use std::{collections::BTreeMap, fmt::Debug, fs, io, path::{Path, PathBuf}};

use eros::IntoUnion;

use crate::opam::{self, ast::{File, Item, Value}, evaluation::Join, version::OpamVersion};

pub mod ast;
mod evaluation;
mod interpolation;
mod parser;
mod system;
pub mod version;
mod conversion;

pub type PackageName = String;
pub use parser::OpamParseError;

#[derive(Clone)]
enum FilterCmp {
    Eq, Ne, Gt, Lt, Ge, Le
}

impl FilterCmp {
    fn from_op(op: &str) -> Option<Self> {
        match op {
            "="  => Some(Self::Eq),
            "!=" => Some(Self::Ne),
            "<"  => Some(Self::Lt),
            "<=" => Some(Self::Le),
            ">"  => Some(Self::Gt),
            ">=" => Some(Self::Ge),
            _ => None,
        }
    }

    fn compare(&self, left: &OpamVersion, right: &OpamVersion) -> bool {
        let cmp = left.cmp(right);
        match self {
            FilterCmp::Eq => cmp.is_eq(),
            FilterCmp::Ne => cmp.is_ne(),
            FilterCmp::Gt => cmp.is_gt(),
            FilterCmp::Lt => cmp.is_lt(),
            FilterCmp::Ge => cmp.is_ge(),
            FilterCmp::Le => cmp.is_le(),
        }
    }
}

impl Debug for FilterCmp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Eq => write!(f, "="),
            Self::Ne => write!(f, "!="),
            Self::Gt => write!(f, ">"),
            Self::Lt => write!(f, "<"),
            Self::Ge => write!(f, ">="),
            Self::Le => write!(f, "<="),
        }
    } 
}

#[derive(Clone)]
pub struct AtomFilter {
    pub package: PackageName,
    constraint: Option<(FilterCmp, OpamVersion)>,
}

impl Debug for AtomFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.constraint {
            None => write!(f, "{}", self.package),
            Some((op, rhs)) => write!(f, "({} {:?} {:?})", self.package, op, rhs)
        }
    }
}

type CnfFilter = Vec<Vec<AtomFilter>>;

#[derive(Debug, Clone)]
pub struct PartialPackage {
    pub manifest: opam::ast::File,
    pub name: PackageName,
    pub version: OpamVersion,
    pub depends: Value,
    pub dependency_constraints: CnfFilter,
}

impl PartialPackage {
    fn from_ast(name: PackageName, version: OpamVersion, manifest: File) -> Self {
        let mut depends = None;

        for item in &manifest.items {
            match item {
                Item::Variable(name, value) if name == "depends" => depends = Some(value.clone()),
                _ => (),
            }
        }

        let ctx = evaluation::Ctx::Formula(Join::And);
        let mut env = system::ENV.opam_env(name.clone(), version.clone(), None);

        let depends = depends.unwrap_or(Value::List(vec![]));
        let depends = depends.eval(&env, true, ctx);

        env.insert("post".to_string(), Value::Bool(true));
        let dependency_constraints = depends.clone().eval(&env, false, ctx).to_filter(&"");

        PartialPackage { manifest, name, version, depends, dependency_constraints }
    }

    pub fn from_file(name: PackageName, version: OpamVersion, file: PathBuf) -> eros::Result<Self, (OpamParseError, io::Error)> {
        let ast = parser::parse(file)?;
        Ok(Self::from_ast(name, version, ast))
    }
}


#[derive(Debug, Clone)]
#[expect(dead_code)]
pub struct Package {
    pub manifest: opam::ast::File,
    pub name: PackageName,
    pub version: OpamVersion,
    // with post=false
    pub dependencies: BTreeMap<PackageName, OpamVersion>,
    // with post=true
    pub post_dependencies: BTreeMap<PackageName, OpamVersion>,
}

impl Package {
    pub fn from_partial(partial: &PartialPackage, resolution: &BTreeMap<PackageName, PartialPackage>) -> Self {
        let PartialPackage { manifest, name, version, depends, dependency_constraints: _ } = partial.clone();

        let ctx = evaluation::Ctx::Formula(Join::And);

        let mut env = system::ENV.opam_env(name.clone(), version.clone(), Some(false));
        let dependencies_cnf = depends.clone().eval(&env, false, ctx).to_filter(&"");

        env.insert("post".to_string(), Value::Bool(true));
        let post_dependencies_cnf = depends.eval(&env, false, ctx).to_filter(&"");

        let mut dependencies = BTreeMap::new();
        let mut post_dependencies = BTreeMap::new();
        cnf_to_deplist(dependencies_cnf, resolution, &mut dependencies);
        cnf_to_deplist(post_dependencies_cnf, resolution, &mut post_dependencies);

        Self {
            manifest,
            name,
            version,
            dependencies,
            post_dependencies,
            
        }
    }
}

fn cnf_to_deplist(cnf: CnfFilter, resolution: &BTreeMap<PackageName, PartialPackage>, dependencies: &mut BTreeMap<PackageName, OpamVersion>) {
    for clause in cnf {
        for literal in clause {
            let Some(resolved) = resolution.get(&literal.package)
                else { continue; };

            let satisfied = literal.constraint
                .map(|(cmp, version)| cmp.compare(&resolved.version, &version))
                .unwrap_or(true);
            if satisfied {
                dependencies.insert(literal.package, resolved.version.clone());
            }
        }
    }
}