use std::{collections::BTreeMap, fs, io::{self, ErrorKind}, path::PathBuf};

use eros::{IntoUnion, Result};

use crate::{config::ProjectConfig, meta::{self, MetaParseError}};

pub type OpamLibName = String;

pub struct Libraries {
    pub libraries: BTreeMap<OpamLibName, Library>,
}

impl Libraries {
    fn empty() -> Self {
        Libraries { libraries: BTreeMap::default() }
    }

    pub fn resolve(config: &ProjectConfig) -> Result<Self, (io::Error, MetaParseError)> {
        let mut libraries = BTreeMap::default();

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
                    let sublibs = meta::parse(&package_name, &package_meta).union()?;

                    for (name, definitions) in sublibs {
                        let lib = Library::from_meta(&name, definitions, config, lib_root.clone());
                        libraries.insert(name, lib);
                    }
                },
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => Err(e).union()?
            }
        }

        // TODO: sort libraries by dependency order

        Ok(Libraries { libraries })
    }

    pub fn external_includes(&self) -> impl Iterator<Item=String> {
        self.libraries
            .iter()
            .flat_map(|(_, lib)| ["-I".to_string(), lib.lib.to_string_lossy().into_owned()])
    }
}

#[derive(Debug)]
pub struct Library {
    pub lib: PathBuf,
    pub archives: Vec<PathBuf>,
    pub requires: Vec<OpamLibName>,
}

impl Library {
    fn from_meta(name: &str, definitions: meta::Variables, config: &ProjectConfig, lib_root: PathBuf) -> Self {
        // lib
        // TODO: use directory when it exists
        let mut lib = lib_root;
        lib.extend(name.split("."));


        let active = if config.release { &["native"] } else { &["byte"] };

        // requires
        let requires = match definitions.get("requires") {
            Some(defs) => meta::evaluate(defs, active),
            None => String::new(),
        };
        let requires: Vec<_> = requires
            .replace(",", " ")
            .split_whitespace()
            .map(ToOwned::to_owned)
            .collect();

        // archives

        let archives = match definitions.get("archive") {
            Some(defs) => meta::evaluate(defs, active),
            None => String::new(),
        };
        let archives: Vec<_> = archives
            .replace(",", " ")
            .split_whitespace()
            .map(|a| lib.clone().join(a))
            .collect();

        Library {
            lib,
            archives,
            requires,
        }
    }
}