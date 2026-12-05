use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

use eros::{Result, IntoUnion};
use walkdir::WalkDir;

use crate::config::{ProjectConfig, SOURCE_FOLDER};
use crate::module_id::ModuleId;
use crate::state::{DummyState, Generated, Source, SourceFiles, Unit, Units};
use crate::utils;

#[derive(Debug)]
pub struct Project<State> {
    pub config: ProjectConfig,
    pub state: State,
}

impl Project<DummyState> {
    pub fn from_config(config: ProjectConfig) -> Project<DummyState> {
        Project { config, state: DummyState }
    }

    pub fn walk_sources(self) -> Result<Project<SourceFiles>, (walkdir::Error,)> {
        let mut source_root = self.config.root.clone();
        source_root.push(SOURCE_FOLDER);

        let walked: Vec<_> = WalkDir::new(&source_root)
            .into_iter()
            .collect::<std::result::Result<_, _>>()
            .union()?;

        // to remain deterministic
        //walked.sort_by_cached_key(|entry1| entry1.path().to_owned());

        let mut sources = SourceFiles(Default::default());
        
        for entry in walked {
            sources.add(&source_root, self.config.root_module(), entry);
        }

        Ok(Project { config: self.config, state: sources })
    }

}

impl Project<SourceFiles> {
    pub fn compute_dependencies(self) -> Project<Units<Source>> {
        let mut units = Units::<Source>(Default::default());

        units.0.insert(self.config.root_module(), Unit::<Source>::new_glue());

        for (id, source) in &self.state.0 {
            let Some(impl_file) = &source.impl_
                else { unreachable!("source module must have at least an implemntation") };

            if id.depth() == 1 && id.name() == "Main" {
                assert!(source.intf_.is_none(), "main module cannot have an interface file");
                units.0.insert(id.clone(), Unit::<Source>::new_main(impl_file.clone()));

                // main module is not part of the root module
                // self.register(id.clone());

                units.register_dependency(id, &self.config.root_module());
                continue;
            } 

            units.0.insert(id.clone(), Unit::<Source>::new_module(
                impl_file.clone(),
                source.intf_.clone()
            ));

            units.register(id.clone());
        }

        for (id, source) in &self.state.0 {
            let Some(impl_file) = &source.impl_
                else { unreachable!("source module must have at least an implemntation") };

            let mut deps = utils::ocamldep(impl_file, true);

            if let Some(intf_file) = &source.intf_ {
                deps.extend(utils::ocamldep(intf_file, false));
            }

            let resolved_deps: Vec<_> =
                deps.into_iter()
                    .filter_map(|referenced_name| {
                        // look for the module in the enclosing scopes, innermost first
                        let mut scope = id.parent();
                        while let Some(s) = scope {
                            let candidate = s.child(&referenced_name);
                            if units.0.contains_key(&candidate) {
                                return Some(candidate);
                            }
                            scope = s.parent();
                        }
                        None
                    }).collect();

            for dep in resolved_deps {
                units.register_dependency(id, &dep);
            }
            //println!("{id}: {}", resolved_deps.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "));
        }

        Project::<Units<Source>> {
            config: self.config,
            state: units,
        }
    }

}

impl Project<Units<Source>> {
    pub fn has_cycle(&self) -> bool {
        self.state.has_cycle(&self.config.root_module())
    }

    pub fn preprocess_units(self) -> Result<Project<Units<Generated>>, (io::Error,)> {
        let mut generated_units = Units::<Generated>(Default::default());

        for (id, unit) in self.state.0 {
            match unit.kind {
                Source::Module { impl_, intf_ } => {
                    let generated_impl= self.config.source_file(&id, "ml");
                    self.config.copy_file_and_prepend_line_directive(&impl_, &generated_impl).union()?;
                    let impl_ = (impl_, generated_impl);

                    let intf_ = intf_.map(|intf_| {
                        let generated_intf = self.config.source_file(&id, "mli");
                        self.config.copy_file_and_prepend_line_directive(&intf_, &generated_intf)?;
                        Ok((intf_, generated_intf))
                    }).transpose().union()?;

                    generated_units.0.insert(
                        id,
                        Unit {
                            kind: Generated::Module { impl_, intf_ },
                            dependencies: unit.dependencies
                        }
                    );
                },
                Source::Glue { submodules } => {
                    let generated = self.config.source_file(&id, "ml-glue");

                    let glue = submodules
                        .iter()
                        .map(|sub| format!("module {} = {}\n", sub.name(), sub.mangled()))
                        .collect::<Vec<_>>().concat();
                    
                    utils::write_to_file(&generated, &glue).union()?;

                    generated_units.0.insert(
                        id,
                        Unit {
                            kind: Generated::Glue { submodules, generated },
                            dependencies: unit.dependencies
                        }
                    );
                },
                Source::Main { impl_ } => {
                    let generated_impl = self.config.source_file(&id, "ml");
                    let generated_intf = self.config.source_file(&id, "mli");

                    self.config.copy_file_and_prepend_line_directive(&impl_, &generated_impl).union()?;
                    utils::write_to_file(&generated_intf, "").union()?;

                    let impl_ = (impl_, generated_impl);
                    let intf_ = generated_intf;

                    generated_units.0.insert(
                        id,
                        Unit {
                            kind: Generated::Main { impl_, intf_ },
                            dependencies: unit.dependencies
                        }
                    );
                },
            }
        }

        Ok(Project { config: self.config, state: generated_units })
    }
}

impl Project<Units<Generated>> {
    fn precompile_glues(&mut self, commands: &mut Vec<(Command, PathBuf)>) {
        for (id, unit) in &mut self.state.0 {
            let Generated::Glue { submodules: _, generated } = &unit.kind
                else { continue; };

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
                .arg(generated);
            commands.push((cmd, output));
        }
    }

    fn compile_unit<'s>(&'s self, id: &'s ModuleId, visited: &mut HashSet<&'s ModuleId>, commands: &mut Vec<(Command, PathBuf)>) {
        if visited.contains(id) {
            return;
        }
        visited.insert(id);
        
        let unit = &self.state.0[id];

        match &unit.kind {
            Generated::Module { impl_: (_, impl_), intf_ } => {
                for dep in &unit.dependencies { self.compile_unit(dep, visited, commands); }

                let has_intf = intf_.is_some();

                intf_.as_ref().map(|(_, intf_)| {
                    let intf_output = self.config.object_file(id, "cmi");
                    commands.push((self.generate_build_file_command(&intf_output, id, &intf_, true, has_intf), intf_output));
                });

                let impl_output = self.config.object_file(id, "cmo");
                commands.push((self.generate_build_file_command(&impl_output, id, &impl_, false, has_intf), impl_output));
            },
            Generated::Glue { submodules, generated: _ } => {
                for sub in submodules {
                    self.compile_unit(sub, visited, commands);
                }
            },
            Generated::Main { impl_: (_, impl_), intf_ } => {
                for dep in &unit.dependencies { self.compile_unit(dep, visited, commands); }

                let intf_output = self.config.object_file(id, "cmi");
                commands.push((self.generate_build_file_command(&intf_output, id, &intf_, true, true), intf_output));

                let impl_output = self.config.object_file(id, "cmo");
                commands.push((self.generate_build_file_command(&impl_output, id, &impl_, false, true), impl_output));
            }
        }
    }

    fn generate_build_file_command(&self, output: &Path, id: &ModuleId, source: &Path, intf: bool, has_intf: bool) -> Command {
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
            .args(id.ancestors().flat_map(|ancestor| ["-open".to_string(), ancestor.mangled()]))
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
        for (id, unit) in &self.state.0 {
            if let Generated::Main{..} = unit.kind {
                main_unit = Some(id);
                continue;
            }

            self.compile_unit(id, &mut visited, &mut commands);
        }

        let lib_output = self.config.object_file(&self.config.root_module(), "cma");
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
