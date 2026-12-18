use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use eros::{IntoUnion, Result, ReshapeUnion};
use thiserror::Error;
use toml::Table;

use crate::actions::{CommandFailed};
use crate::meta::MetaParseError;
use crate::module_id::ModuleId;
use crate::project::Project;
use crate::toolchain::Runner;
use crate::{library::Libraries, utils};

const MANIFEST: &str = "palm.toml";
pub const BUILD_FOLDER: &str = ".palm";
pub const SOURCE_FOLDER: &str = "src";
const OBJECT_FOLDER: &str = "obj";
const DEPENDENCIES_FOLDER: &str = "dep";

#[derive(Debug)]
pub struct ProjectConfig {
    pub name: String,
    pub root: PathBuf,
    #[expect(unused)]
    pub dependencies: Vec<String>,
    pub release: bool,
    pub debug: bool,
}

#[derive(Debug, Clone, Error)]
pub enum ConfigParseError {
    #[error("syntax error in {MANIFEST}: {0}")]
    Syntax(&'static str),
    #[error("could not find a {MANIFEST}")]
    ManifestNotFound,
    #[error("invalid project name `{0}`")]
    IncorrectProjectName(String),
}

impl ProjectConfig {
    pub fn from_root(mut root: PathBuf) -> Result<Self, (io::Error, toml::de::Error, ConfigParseError)> {
        loop {
            let mut manifest_path = root.clone();
            manifest_path.push(MANIFEST);

            // yes, this is a TOCTOU
            if fs::exists(manifest_path).union()? {
                break;
            }

            if !root.pop() {
                return Err(ConfigParseError::ManifestNotFound).union()?;
            }
        }

        ProjectConfig::from_root_exact(root)
    }

    pub fn from_root_exact(root: PathBuf) -> Result<Self, (io::Error, toml::de::Error, ConfigParseError)> {
        let mut manifest_path = root.clone();
        manifest_path.push(MANIFEST);
        let manifest_source = fs::read_to_string(&manifest_path)
            .map_err(|_| ConfigParseError::ManifestNotFound).union()?;

        let table = manifest_source.parse::<Table>().union()?;

        let package = table
            .get("package").ok_or(ConfigParseError::Syntax("section `package` is missing")).union()?
            .as_table().ok_or(ConfigParseError::Syntax("section `package` is missing")).union()?;

        let name = package
            .get("name").ok_or(ConfigParseError::Syntax("field `name` of section `package` is missing")).union()?
            .as_str().ok_or(ConfigParseError::Syntax("field `name` of section `package` is missing")).union()?
            .to_owned();

        if !is_valid_project_name(&name) {
            // return is mandatory to satisfy the borrow checker,
            // even though it is never reached
            return Err(ConfigParseError::IncorrectProjectName(name)).union()?;
        }

        let dependencies = match table.get("dependencies") {
            Some(deps) => {
                let deps = deps.as_table().ok_or(ConfigParseError::Syntax("section `dependencies` is missing")).union()?;
                let deps = deps.iter().map(|(name, _version)| {
                    name.clone()
                    // TODO: dependency versioning
                }).collect();

                deps
            },
            None => Vec::new(),
        };

        Ok(ProjectConfig { name, root, dependencies, release: false, debug: false })
    }

    pub fn root_module(&self) -> ModuleId {
        ModuleId::root(&self.name)
    }

    pub fn source_file(&self, module_id: &ModuleId, ext: &str) -> PathBuf {
        let mut path= self.source_root();
        path.push(module_id.mangled());
        path.set_extension(ext);

        path
    }

    pub fn object_file(&self, module_id: &ModuleId, ext: &str) -> PathBuf {
        let mut path= self.object_root();
        path.push(module_id.mangled());
        path.set_extension(ext);

        path
    }

    pub fn executable_file(&self, ext: &str) -> PathBuf {
        let mut path = self.object_root();
        path.push(&self.name);
        path.set_extension(ext);

        path
    }

    pub fn state_root(&self) -> PathBuf {
        let mut path = self.root.clone();
        path.push(BUILD_FOLDER);

        path
    }

    fn source_root(&self) -> PathBuf {
        let mut path = self.state_root();
        path.push(SOURCE_FOLDER);

        path
    }

    pub fn object_root(&self) -> PathBuf {
        let mut path = self.state_root();
        path.push(OBJECT_FOLDER);

        path
    }

    pub fn dependency_root(&self) -> PathBuf {
        let mut path = self.state_root();
        path.pop();
        path.push(DEPENDENCIES_FOLDER);

        path
    }

    pub fn runner(&self) -> Runner {
        if self.release { Runner::NATIVE } else { Runner::BYTECODE }
    }

    pub fn copy_file_and_prepend_line_directive(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut from_file = File::open(from)?;
        utils::ensure_parent_exists(to)?;
        let mut to_file = File::create(to)?;

        let virtual_path = from.strip_prefix(self.root.clone()).unwrap();
        let directive = format!("# 0 \"{}\"\n", virtual_path.display());

        to_file.write_all(directive.as_bytes())?;
        io::copy(&mut from_file, &mut to_file)?;

        Ok(())
    }

    pub fn create_state(&self) -> io::Result<()> {
        let mut build_root = self.root.clone();
        build_root.push(BUILD_FOLDER);
        fs::create_dir_all(build_root)?;
        fs::create_dir_all(self.source_root())?;
        fs::create_dir_all(self.object_root())?;

        Ok(())
    }

    pub fn clean(&self) -> io::Result<()> {
        match fs::remove_dir_all(self.state_root()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,    
        }
    }

    pub fn build(self) -> Result<Self, (walkdir::Error, io::Error, CommandFailed, MetaParseError)> {
        let libraries = Libraries::resolve(&self).widen()?;

        // eprintln!("Libs:");
        // for (name, lib) in &libraries.libraries {
        //     dbg!();
        //     eprintln!("  {name}: {lib:?}");
        // }

        let project = Project::from_config(self);
        let project =  project.walk_sources().widen()?;
        let project = project.compute_dependencies();

        if project.has_cycle() {
            panic!("dependency cycle detected");
        }

        project.build(libraries).widen()?;

        Ok(project.config)
    }
}

fn is_valid_project_name(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}