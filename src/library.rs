use std::{collections::{BTreeMap, HashSet}, fs, io::{self, ErrorKind}, path::PathBuf};

use eros::{IntoUnion, Result};

use crate::{config::ProjectConfig, meta::{self, MetaParseError}};

pub type OpamLibName = Vec<String>;

pub struct Libraries {
    libraries: Vec<(OpamLibName, Library)>,
}

impl Libraries {
    fn empty() -> Self {
        Libraries { libraries: Vec::default() }
    }

    pub fn resolve(config: &ProjectConfig) -> Result<Self, (io::Error, MetaParseError)> {
        for dep in &config.dependencies {
            println!("{dep}");
        }

        let mut library_index = BTreeMap::default();

        if !fs::exists(config.dependency_root()).union()? {
            return Ok(Libraries::empty());
        }

        let mut lib_root = config.dependency_root();
        lib_root.push("lib");
        
        for package in fs::read_dir(&lib_root).union()? {
            let Ok(package) = package else { continue; };
            let Ok(metadata) = package.metadata() else { continue; };
            if !metadata.is_dir() { continue; }
            
            let package_name = &package.path()
                .file_name()
                .expect("unreachable: path is not empty")
                .to_string_lossy()
                .into_owned();

            let mut meta_path = package.path();
            meta_path.push("META");

            match fs::read_to_string(&meta_path) {
                Ok(package_meta) => {
                    let sublibs = meta::parse(package_name, &package_meta).union()?;

                    for (name, definitions) in sublibs {
                        let (name, lib) = Library::from_meta(&library_index, &name, definitions, config, lib_root.clone());
                        library_index.insert(name, lib);
                    }
                },
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => Err(e).union()?
            }
        }

        let mut libraries = Vec::new();
        let mut visited = HashSet::new();
        let mut iter = library_index.keys();
        while let Some(id) = iter.next() {
            Self::visit_library(id, &library_index, &mut visited, &mut libraries);
        }

        Ok(Libraries { libraries })
    }

    pub fn external_includes(&self) -> impl Iterator<Item=String> {
        self.libraries
            .iter()
            .flat_map(|(_, lib)| ["-I".to_string(), lib.directory.to_string_lossy().into_owned()])
    }

    pub fn archives(&self) -> impl Iterator<Item=&PathBuf> {
        self.libraries.iter().flat_map(|(_, lib)| &lib.archives)
    }

    fn visit_library<'a>(id: &'a OpamLibName, library_index: &'a BTreeMap<OpamLibName, Library>, visited: &mut HashSet<&'a OpamLibName>, libraries: &mut Vec<(OpamLibName, Library)>) {
        if visited.contains(id) {
            return;
        }
        visited.insert(id);
        
        let lib = &library_index[id];

        for dep in &lib.requires {
            Self::visit_library(dep, library_index, visited, libraries);
        }

        libraries.push((id.clone(), lib.clone()));
    }
}

#[derive(Debug, Clone)]
pub struct Library {
    pub directory: PathBuf,
    pub archives: Vec<PathBuf>,
    pub requires: Vec<OpamLibName>,
}

impl Library {
    fn from_meta(
        library_index: &BTreeMap<OpamLibName, Library>, 
        name: &str,
        definitions: meta::Variables,
        config: &ProjectConfig,
        lib_root: PathBuf
    ) -> (OpamLibName, Self) {
        let mut name: Vec<_> = name.split(".").map(ToOwned::to_owned).collect();

        // directory
        let mut directory;
        if name.len() == 1 {
            directory = lib_root.join(&name[0]);
        } else {
            let last = name.pop().expect("empty library name");
            directory = library_index[&name].directory.clone();
            name.push(last);
        }
        
        match definitions.get("directory").map(|d| meta::evaluate(d, &[])) {
            None => (),
            Some(dir) =>
                match dir.chars().next() {
                    None => (),
                    Some('+') => directory = PathBuf::from(dir), 
                    _ => directory.push(dir),
                },
        };

        let active = if config.release { &["native"] } else { &["byte"] };

        // requires
        let requires = match definitions.get("requires") {
            Some(defs) => meta::evaluate(defs, active),
            None => String::new(),
        };
        let requires: Vec<_> = requires
            .replace(",", " ")
            .split_whitespace()
            .map(|s| s.split('.').map(ToOwned::to_owned).collect())
            .collect();

        // archives

        let archives = match definitions.get("archive") {
            Some(defs) => meta::evaluate(defs, active),
            None => String::new(),
        };
        let archives: Vec<_> = archives
            .replace(",", " ")
            .split_whitespace()
            .map(|a| directory.clone().join(a))
            .collect();

        let lib = Library {
            directory,
            requires,
            archives,
        };
        (name, lib)
    }
}