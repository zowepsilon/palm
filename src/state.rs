use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::module_id::ModuleId;

const VALID_EXTENSIONS: [&str; 2] = ["ml", "mli"];

pub struct DummyState;
pub struct SourceFiles(pub BTreeMap<ModuleId, SourceFile>);
pub struct Units<Kind>(pub BTreeMap<ModuleId, Unit<Kind>>);

impl SourceFiles {
    pub fn add(&mut self, source_root: &Path, root_id: ModuleId, entry: walkdir::DirEntry) {
        if !entry.file_type().is_file() { return; }

        let Some(extension) = entry.path().extension()
            else { return; };
        let extension = extension.to_str().unwrap().to_owned();
        if !VALID_EXTENSIONS.contains(&extension.as_str()) {
            return;
        }

        let source_path = entry.path();
        let module_path = source_path.strip_prefix(source_root).unwrap();
        let module_path = module_path.with_extension("");
        let module_path = module_path.to_str().unwrap().to_owned();
        let id = module_path.split('/')
            .fold(root_id, |id, name| id.child(name));

        let source_path = source_path.canonicalize().unwrap();

        if !self.0.contains_key(&id) {
            self.0.insert(id.clone(), SourceFile::empty());
        }

        let unit = self.0.get_mut(&id).unwrap();

        unit.merge(source_path, &extension);
    }
}

impl Units<Source> {
    pub fn register_dependency(&mut self, dependent: &ModuleId, dependency: &ModuleId) {
        self.0.get_mut(dependent).unwrap().dependencies.push(dependency.clone());
    }

    pub fn register(&mut self, id: ModuleId) {
        // the package's root module has no parent
        let Some(parent) = id.parent()
            else { return; };

        if !self.0.contains_key(&parent) {
            self.0.insert(parent.clone(), Unit::<Source>::new_glue());
            self.register(parent.clone());
        }

        match &mut self.0.get_mut(&parent).unwrap().kind {
            Source::Glue { submodules , ..} => {
                submodules.push(id.clone());
            },
            _ => todo!("merge generated submodules and user-provided submodules")
        }

        self.register_dependency(&parent, &id);
    }

}

impl<Kind> Units<Kind> {
    pub fn has_cycle(&self, from: &ModuleId) -> bool {
        #[derive(PartialEq)]
        enum State { Visiting, Visited }

        fn traversal<'u, Kind>(units: &'u Units<Kind>, visited: &mut HashMap<&'u ModuleId, State>, id: &'u ModuleId) -> bool {
            use std::collections::hash_map::Entry::{Occupied, Vacant};
            match visited.entry(id) {
                Vacant(entry) => entry.insert(State::Visiting),
                Occupied(entry) => return *entry.get() == State::Visiting,
            };

            let unit = &units.0[id];

            for dep in &unit.dependencies {
                if traversal(units, visited, dep) { return true; }
            }
            
            *visited.get_mut(id).unwrap() = State::Visited;
            false
        }

        traversal(self, &mut HashMap::new(), from)
    }
}

#[derive(Debug)]
pub struct SourceFile {
    pub impl_: Option<PathBuf>,
    pub intf_: Option<PathBuf>,
}

impl SourceFile {
    fn empty() -> Self {
        SourceFile { impl_: None, intf_: None }
    }

    fn merge(&mut self, file: PathBuf, extension: &str) {
        match extension {
            "ml" =>
                if self.impl_.is_none() {
                    self.impl_ = Some(file);
                } else {
                    unreachable!("implementation file `{}` passed twice!", file.display());
                },
            "mli" =>
                if self.intf_.is_none() {
                    self.intf_ = Some(file);
                } else {
                    unreachable!("interface file {} passed twice!", file.display());
                },
            other => unreachable!("VALID_EXTENSIONS is out of sync: unknown extension `{other}`")
        }
    }
}

pub enum Source {
    Module {
        impl_: PathBuf,
        intf_: Option<PathBuf>,
    },
    Main {
        impl_: PathBuf,
    },
    Glue {
        submodules: Vec<ModuleId>,
    }
}

pub enum Generated {
    Glue {
        submodules: Vec<ModuleId>,
        generated: PathBuf,
    },
    Module {
        impl_: (PathBuf, PathBuf),
        intf_: Option<(PathBuf, PathBuf)>,
    },
    Main {
        impl_: (PathBuf, PathBuf),
        intf_: PathBuf,
    }
}

#[derive(Debug)]
pub struct Unit<Kind> {
    pub kind: Kind,
    pub dependencies: Vec<ModuleId>,
}

impl Unit<Source> {
    pub fn new_glue() -> Self {
        Unit {
            kind: Source::Glue { submodules: Vec::new() },
            dependencies: Vec::new(),
        }
    }

    pub fn new_module(impl_: PathBuf, intf_: Option<PathBuf>) -> Self {
        Unit {
            kind: Source::Module { impl_, intf_ },
            dependencies: Vec::new(),
        }
    }

    pub fn new_main(impl_: PathBuf) -> Self {
        Unit {
            kind: Source::Main { impl_ },
            dependencies: Vec::new(),
        }
    }
}