use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io, mem};

use toml::Table;
use walkdir::WalkDir;

use crate::utils;

pub type Id = Vec<String>;
pub type IdRef<'a> = &'a <Id as std::ops::Deref>::Target;

const MANIFEST: &str = "palm.toml";
const BUILD_FOLDER: &str = ".palm";
const SOURCE_FOLDER: &str = "src";
const OBJECT_FOLDER: &str = "obj";
const VALID_EXTENSIONS: [&str; 2] = ["ml", "mli"];

#[derive(Debug)]
pub struct Project {
    pub config: ProjectConfig,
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
                Err(_) => panic!("failed to read `{}`", MANIFEST),
            };

        Project {
            config: ProjectConfig { name, root },
            sources: HashMap::new(),
            units: HashMap::new(),
        }
    }

    pub fn walk_sources(&mut self) {
        let mut source_root = self.config.root.clone();
        source_root.push(SOURCE_FOLDER);

        let walked = WalkDir::new(&source_root)
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        // to remain deterministic
        //walked.sort_by_cached_key(|entry1| entry1.path().to_owned());
        
        for entry in walked {
            self.add_source(&source_root, entry);
        }
    }

    fn add_source(&mut self, source_root: &Path, entry: walkdir::DirEntry) {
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
        let mut id = vec![utils::ocaml_capitalize(&self.config.name)];
        id.extend(module_path.split('/').map(utils::ocaml_capitalize));

        let source_path = source_path.canonicalize().unwrap();

        if !self.sources.contains_key(&id) {
            self.sources.insert(id.clone(), SourceFile::empty());
        }

        let unit = self.sources.get_mut(&id).unwrap();

        unit.merge(source_path, &extension);
    }

}

impl Project {
    pub fn build_glue(&mut self) {
        let sources = mem::take(&mut self.sources);

        self.units.insert(vec![utils::ocaml_capitalize(&self.config.name)], CompilationUnit::new_glue());

        for (id, source) in &sources {
            let Some(impl_file) = &source.impl_file
                else { unreachable!("source module must have at least an implemntation") };

            if id.len() == 2 && &id[1] == "Main" {
                assert!(source.intf_file.is_none(), "main module cannot have an interface file");
                self.units.insert(id.clone(), CompilationUnit::new_main(impl_file.clone()));

                // main module is not part of the root module
                // self.register_unit(id.to_vec());

                self.register_depends_on(id, &[utils::ocaml_capitalize(&self.config.name)]);
                continue;
            } 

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
                deps.extend(utils::ocamldep(intf_file, false));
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
                self.register_depends_on(id, &dep);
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
            self.units.insert(parent.to_vec(), CompilationUnit::new_glue());
            self.register_unit(parent.to_vec());
        }

        match &mut self.units.get_mut(parent).unwrap().kind {
            CompilationUnitKind::ModuleGlue { submodules , ..} => {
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

impl Project {
    pub fn has_cycle(&self) -> bool {
        #[derive(PartialEq)]
        enum State { Visiting, Visited }

        fn traversal<'p>(project: &'p Project, visited: &mut HashMap<IdRef<'p>, State>, id: IdRef<'p>) -> bool {
            use std::collections::hash_map::Entry::{Occupied, Vacant};
            match visited.entry(id) {
                Vacant(entry) => entry.insert(State::Visiting),
                Occupied(entry) => return *entry.get() == State::Visiting,
            };

            let unit = &project.units[id];

            for dep in &unit.dependencies {
                if traversal(project, visited, dep) { return true }
            }
            
            *visited.get_mut(id).unwrap() = State::Visited;
            false
        }

        let pkg_name = utils::ocaml_capitalize(&self.config.name);
        traversal(self, &mut HashMap::new(), &[pkg_name])
    }

    pub fn init_build_folder(&mut self) {
        let mut build_root = self.config.root.clone();
        build_root.push(BUILD_FOLDER);

        fs::create_dir_all(build_root).unwrap();
    }

    pub fn preprocess_units(&mut self) {
        for (id, unit) in &mut self.units {
            use CompilationUnitKind::*;
            match &mut unit.kind {
                ModuleGlue { submodules, glue_file } => {
                    debug_assert!(glue_file.is_none());
                    let glue_path = self.config.source_file(id, "ml-glue");

                    let glue = submodules
                        .iter_mut()
                        .map(|sub_path| {
                            let name = sub_path.last().unwrap();
                            format!("module {} = {}\n", name, sub_path.join("__"))
                        }).collect::<Vec<_>>().concat();
                    
                    utils::write_to_file(&glue_path, &glue).unwrap();
                    *glue_file = Some(glue_path);
                },
                OcamlImpl { impl_source, impl_copied } => {
                    debug_assert!(impl_copied.is_none());
                    let impl_path = self.config.source_file(id, "ml");
                    
                    self.config.copy_file_and_prepend_line(impl_source, &impl_path).unwrap();
                    *impl_copied = Some(impl_path);
                },
                OcamlImplAndIntf { impl_source, impl_copied, intf_source, intf_copied } => {
                    debug_assert!(impl_copied.is_none());
                    debug_assert!(intf_copied.is_none());
                    let impl_path = self.config.source_file(id, "ml");
                    let intf_path = self.config.source_file(id, "mli");
                    
                    self.config.copy_file_and_prepend_line(impl_source, &impl_path).unwrap();
                    self.config.copy_file_and_prepend_line(intf_source, &intf_path).unwrap();
                    *impl_copied = Some(impl_path);
                    *intf_copied = Some(intf_path);
                },
                OCamlMain { impl_source, impl_copied, intf_copied } => {
                    debug_assert!(impl_copied.is_none());
                    debug_assert!(intf_copied.is_none());

                    let impl_path = self.config.source_file(id, "ml");
                    let intf_path = self.config.source_file(id, "mli");

                    self.config.copy_file_and_prepend_line(impl_source, &impl_path).unwrap();
                    utils::write_to_file(&intf_path, "").unwrap();

                    *impl_copied = Some(impl_path);
                    *intf_copied = Some(intf_path);
                },
            }
        }
    }

    fn precompile_glues(&mut self, commands: &mut Vec<(Command, PathBuf)>) {
        for (id, unit) in &mut self.units {
            let CompilationUnitKind::ModuleGlue { submodules: _, glue_file } = &unit.kind
                else { continue; };

            let glue_file = glue_file.as_ref().unwrap();
            let output = self.config.object_file(id, "cmo");

            let mut cmd = Command::new("ocamlc");
            cmd
                .arg("-nopervasives")
                .arg("-nostdlib")
                .arg("-no-alias-deps")
                .arg("-opaque")
                .arg("-w")
                .arg("-49")
                .arg("-c")
                .arg("-o")
                .arg(&output)
                .arg("-impl")
                .arg(glue_file);
            commands.push((cmd, output));
        }
    }

    fn compile_unit<'s>(&'s self, id: IdRef<'s>, visited: &mut HashSet<IdRef<'s>>, commands: &mut Vec<(Command, PathBuf)>) {
        if visited.contains(id) {
            return;
        }
        visited.insert(id);
        
        let unit = &self.units[id];

        use CompilationUnitKind::*;
        match &unit.kind {
            ModuleGlue { submodules, glue_file: _ } => {
                for sub in submodules {
                    self.compile_unit(sub, visited, commands);
                }
            },
            OcamlImpl { impl_source: _, impl_copied } => {
                for dep in &unit.dependencies { self.compile_unit(dep, visited, commands); }

                let output = self.config.object_file(id, "cmo");
                commands.push((self.generate_build_file_command(&output, id, impl_copied.as_ref().unwrap(), false, false), output));
            },
            OcamlImplAndIntf { impl_source: _, impl_copied, intf_source: _, intf_copied } => {
                for dep in &unit.dependencies { self.compile_unit(dep, visited, commands); }

                let intf_output = self.config.object_file(id, "cmi");
                let impl_output = self.config.object_file(id, "cmo");
                commands.push((self.generate_build_file_command(&intf_output, id, intf_copied.as_ref().unwrap(), true, true), intf_output));
                commands.push((self.generate_build_file_command(&impl_output, id, impl_copied.as_ref().unwrap(), false, true), impl_output));
            },
            OCamlMain { impl_source: _, impl_copied, intf_copied } => {
                for dep in &unit.dependencies { self.compile_unit(dep, visited, commands); }

                let intf_output = self.config.object_file(id, "cmi");
                let impl_output = self.config.object_file(id, "cmo");
                commands.push((self.generate_build_file_command(&intf_output, id, intf_copied.as_ref().unwrap(), true, true), intf_output));
                commands.push((self.generate_build_file_command(&impl_output, id, impl_copied.as_ref().unwrap(), false, true), impl_output));
            }
        }
    }

    fn generate_build_file_command(&self, output: &Path, id: IdRef, source: &Path, intf: bool, has_intf: bool) -> Command {
        let mut cmd = Command::new("ocamlc");
        cmd
            .arg("-no-alias-deps")
            .arg("-opaque")
            .arg("-c")
            .arg("-I")
            .arg(self.config.object_root());
        
        if !intf && has_intf {
            // https://github.com/ocaml/dune/blob/55b12ccc0c838754c17df67827b21066fbbca9dd/src/dune_rules/module_compilation.ml#L4
            cmd.arg("-intf-suffix").arg(".ml");
        }

        cmd
            .args(id.iter().skip(1).scan(vec![&*id[0]], |partial_id, last| {
                let arg = ["-open".to_string(), partial_id.join("__")];
                partial_id.push(&**last);
                Some(arg)
            }).flatten())
            .arg("-o")
            .arg(output)
            .arg(if intf { "-intf" } else { "-impl" })
            .arg(source);

        cmd
    }

    pub fn compile_units(&mut self) -> Vec<(Command, PathBuf)> {
        let mut commands = Vec::new();

        self.precompile_glues(&mut commands);
        fs::create_dir_all(self.config.object_root()).unwrap();

        let mut visited = HashSet::new();
        let mut main_unit = None;
        use CompilationUnitKind::*;
        for (id, unit) in &self.units {
            if let OCamlMain{..} = unit.kind {
                main_unit = Some(id);
                continue;
            }

            self.compile_unit(id, &mut visited, &mut commands);
        }

        let root_module = [utils::ocaml_capitalize(&self.config.name)];
        let lib_output = self.config.object_file(&root_module, "cma");
        let mut link_cmd = Command::new("ocamlc");
        link_cmd
            .arg("-a")
            .arg("-o")
            .arg(&lib_output)
            .args(commands.iter()
                .map(|(_, out)| out)
                .filter(|out| out.extension().is_some_and(|ext| ext.to_string_lossy() == "cmo"))
            );

        if let Some(id)= main_unit {
            self.compile_unit(id, &mut visited, &mut commands);
            let main_object_file = self.config.object_file(id, "cmo");

            let mut exec_file = self.config.object_root();
            exec_file.push(self.config.name.clone());
            exec_file.set_extension("mlexe");

            let mut exec_cmd = Command::new("ocamlc");
            exec_cmd
                .arg("-o")
                .arg(&exec_file)
                .arg(&lib_output)
                .arg(main_object_file);

            commands.push((link_cmd, lib_output));
            commands.push((exec_cmd, exec_file));
        } else {
            commands.push((link_cmd, lib_output));
        }

        commands
    }
}

#[derive(Debug)]
pub struct ProjectConfig {
    pub name: String,
    pub root: PathBuf,
}

impl ProjectConfig {
    fn source_file(&self, module_id: IdRef, ext: &str) -> PathBuf {
        let mut path= self.source_root();
        //path.push(module_id.join("__"));
        path.push(module_id.join("__"));
        //path.extend(module_id);
        path.set_extension(ext);

        path
    }

    fn object_file(&self, module_id: IdRef, ext: &str) -> PathBuf {
        let mut path= self.object_root();
        path.push(module_id.join("__"));
        //path.extend(module_id);
        path.set_extension(ext);

        path
    }

    fn source_root(&self) -> PathBuf {
        let mut path = self.root.clone();
        path.push(BUILD_FOLDER);
        path.push(self.name.clone());
        path.push(SOURCE_FOLDER);

        path
    } 

    fn object_root(&self) -> PathBuf {
        let mut path = self.root.clone();
        path.push(BUILD_FOLDER);
        path.push(self.name.clone());
        path.push(OBJECT_FOLDER);

        path
    }

    fn copy_file_and_prepend_line(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut from_file = File::open(from)?;
        utils::ensure_parent_exists(to)?;
        let mut to_file = File::create(to)?;

        
        let virtual_path = from.strip_prefix(self.root.clone()).unwrap();
        let directive = format!("# 0 \"{}\"\n", virtual_path.display());

        to_file.write_all(directive.as_bytes())?;
        io::copy(&mut from_file, &mut to_file)?;

        Ok(())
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

    fn merge(&mut self, file: PathBuf, extension: &str) {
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
    name.to_string()
}

#[derive(Debug)]
pub enum CompilationUnitKind {
    ModuleGlue {
        submodules: Vec<Id>,
        glue_file: Option<PathBuf>,
    },
    OcamlImpl {
        impl_source: PathBuf,
        impl_copied: Option<PathBuf>,
    },
    OcamlImplAndIntf {
        impl_source: PathBuf,
        impl_copied: Option<PathBuf>,

        intf_source: PathBuf,
        intf_copied: Option<PathBuf>,
    },
    OCamlMain {
        impl_source: PathBuf,
        impl_copied: Option<PathBuf>,
        intf_copied: Option<PathBuf>,
    }
}

#[derive(Debug)]
pub struct CompilationUnit {
    pub kind: CompilationUnitKind,
    pub dependencies: Vec<Id>,
    pub dependents: Vec<Id>,
}

impl CompilationUnit {
    fn new_glue() -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::ModuleGlue {
                submodules: Vec::new(),
                glue_file: None,
            },
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }

    fn new_impl(impl_source: PathBuf) -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::OcamlImpl {
                impl_source,
                impl_copied: None,
            },
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }

    fn new_impl_and_intf(impl_source: PathBuf, intf_source: PathBuf) -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::OcamlImplAndIntf {
                impl_source,
                impl_copied: None,
                intf_source,
                intf_copied: None,
            },
            dependencies: Vec::new(),
            dependents: Vec::new()
        }
    }

    fn new_main(impl_source: PathBuf) -> Self {
        CompilationUnit {
            kind: CompilationUnitKind::OCamlMain { impl_source, impl_copied: None, intf_copied: None },
            dependencies: Vec::new(),
            dependents: Vec::new(),
        }
    }
}