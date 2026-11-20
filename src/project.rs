use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, mem};

use toml::Table;
use walkdir::WalkDir;

use crate::utils;

pub type Id = Vec<String>;
pub type IdRef<'a> = &'a <Id as std::ops::Deref>::Target;

const MANIFEST: &'static str = "mog.toml";
const BUILD_FOLDER: &'static str = ".mog";
const SOURCE_FOLDER: &'static str = "src";
const VALID_EXTENSIONS: [&'static str; 2] = ["ml", "mli"];

#[derive(Debug)]
pub struct Project {
    pub name: String,
    pub root: PathBuf,
    pub source_root: PathBuf,
    pub sources: HashMap<Id, SourceFile>,
    pub units: HashMap<Id, CompilationUnit>,
}

impl Project {
    pub fn new(root: PathBuf) -> Self {
        let mut manifest_path = root.clone();
        manifest_path.push(MANIFEST);

        let name =
            match fs::read_to_string(&manifest_path) {
                Ok(contents) => parse_manifest(&contents),
                Err(_) => panic!("failed to read `mog.toml`"),
            };

        let mut source_root = root.clone();
        source_root.push(SOURCE_FOLDER);

        Project {
            name,
            root,
            source_root,
            sources: HashMap::new(),
            units: HashMap::new(),
        }
    }

    pub fn walk_sources(&mut self) {
        WalkDir::new(&self.source_root)
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .into_iter()
            .for_each(|entry| self.add_source(entry));
    }

    fn add_source(&mut self, entry: walkdir::DirEntry) {
        if !entry.file_type().is_file() { return; }

        let Some(extension) = entry.path().extension()
            else { return; };
        let extension = extension.to_str().unwrap().to_owned();
        if !VALID_EXTENSIONS.contains(&extension.as_str()) {
            return;
        }

        let source_path = entry.path();
        let module_path = source_path.strip_prefix(&self.source_root).unwrap();
        let module_path = module_path.with_extension("");
        let module_path = module_path.to_str().unwrap().to_owned();
        let mut id = vec![utils::ocaml_capitalize(&self.name)];
        id.extend(module_path.split('/').map(utils::ocaml_capitalize));

        let source_path = source_path.canonicalize().unwrap();

        if !self.sources.contains_key(&id) {
            self.sources.insert(id.clone(), SourceFile::empty());
        }

        let unit = self.sources.get_mut(&id).unwrap();

        unit.merge(source_path, &extension);
    }

    pub fn build_glue(&mut self) {
        let sources = mem::take(&mut self.sources);

        for (id, source) in &sources {
            let Some(impl_file) = &source.impl_file
                else { unreachable!("source module must have at least an implemntation") };

            match &source.intf_file {
                None => {
                    self.units.insert(id.clone(), CompilationUnit::new_impl(
                        impl_file.clone()
                    ));
                },
                Some(intf_file) => {
                    self.units.insert(id.clone(), CompilationUnit::new_impl_and_intf(
                        impl_file.clone(),
                        intf_file.clone(),
                    ));
                },
            }

            self.register_unit(id.to_vec());
        }

        self.sources = sources;
    }

    pub fn build_dep_with_ocamldep(&mut self) {
        let sources = mem::take(&mut self.sources);

        for (id, source) in &sources {
            let Some(impl_file) = &source.impl_file
                else { unreachable!("source module must have at least an implemntation") };

            let mut deps = utils::ocamldep(impl_file, true);

            if let Some(intf_file) = &source.intf_file {
                deps.extend(utils::ocamldep(intf_file, false).into_iter());
            }

            let parent = &id[..id.len()-1];
            let resolved_deps: Vec<_> =
                deps.into_iter()
                    .filter_map(|referenced_name| {
                        let mut dependency_tries = parent.to_vec();
                        dependency_tries.push(referenced_name);

                        while dependency_tries.len() > 1 && !self.units.contains_key(&dependency_tries) {
                            dependency_tries.remove(dependency_tries.len()-2);
                        }
                        
                        if dependency_tries.len() == 1 {
                            None
                        } else {
                            Some(dependency_tries)
                        }
                    }).collect();
            
            for dep in resolved_deps {
                self.register_depends_on(&id, &dep);
            }
            //println!("{}: {}", id.join("."), resolved_deps.map(|i| i.join(".")).collect::<Vec<_>>().join(", "));
        }

        self.sources = sources;
    }

    fn register_unit(&mut self, id: Id) {
        // top-level modules don't have a parent with an empty path
        if id.len() <= 1 {
            return;
        }

        let parent = &id[..id.len()-1];
        if !self.units.contains_key(parent) {
            self.units.insert(parent.to_vec(), CompilationUnit::new_glue(parent.to_vec(), &self.root));
            self.register_unit(parent.to_vec());
        }

        match &mut self.units.get_mut(parent).unwrap().kind {
            CompilationUnitKind::ModuleGlue { submodules } => {
                submodules.push(id.clone());
            },
            _ => todo!("merge generated submodules and user-provided submodules")
        }

        self.register_depends_on(parent, &id);
    }

    fn register_depends_on(&mut self, dependent: IdRef, dependency: IdRef) {
        self.units.get_mut(dependent).unwrap().dependencies.push(dependency.to_vec());
        self.units.get_mut(dependency).unwrap().dependents.push(dependent.to_vec());
    }
}

#[derive(Debug)]
pub struct SourceFile {
    pub impl_file: Option<PathBuf>,
    pub intf_file: Option<PathBuf>,
}

impl SourceFile {
    fn empty() -> Self {
        SourceFile { impl_file: None, intf_file: None }
    }

    fn merge<'a, 'b>(&'a mut self, file: PathBuf, extension: &'b str) {
        match extension {
            "ml" =>
                if self.impl_file.is_none() {
                    self.impl_file = Some(file);
                } else {
                    unreachable!("implementation file `{}` passed twice!", file.display());
                },
            "mli" =>
                if self.intf_file.is_none() {
                    self.intf_file = Some(file);
                } else {
                    unreachable!("interface file {} passed twice!", file.display());
                },
            other => unreachable!("VALID_EXTENSIONS is out of sync: unknown extension `{other}`")
        }
    }
}

fn parse_manifest(manifest_source: &str) -> String {
    let table = manifest_source.parse::<Table>().unwrap();

    let name = table["package"].as_table().unwrap()["name"].as_str().unwrap();
    let name = name.to_string();
    
    name
}

#[derive(Debug)]
pub enum CompilationUnitKind {
    ModuleGlue { submodules: Vec<Id> },
    OcamlImpl,
    OcamlImplAndIntf {
        intf_file: PathBuf,
    },
}

#[derive(Debug)]
pub struct CompilationUnit {
    pub kind: CompilationUnitKind,
    pub file: PathBuf,
    pub dependencies: Vec<Id>,
    pub dependents: Vec<Id>,
}

impl CompilationUnit {
    fn new_glue(id: Id, root: &Path) -> Self {
        let mut file = PathBuf::from(root);
        file.push(BUILD_FOLDER);
        file.push("glue");
        file.push(id.join("__"));
        file.add_extension("ml-gen");

        CompilationUnit {
            kind: CompilationUnitKind::ModuleGlue {
                submodules: Vec::new()
            },
            file,
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }

    fn new_impl(file: PathBuf) -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::OcamlImpl,
            file,
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }

    fn new_impl_and_intf(impl_file: PathBuf, intf_file: PathBuf) -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::OcamlImplAndIntf { intf_file },
            file: impl_file,
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }
}