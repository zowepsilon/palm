use std::{collections::HashSet, path::PathBuf, process::Command};

use crate::{config::ProjectConfig, module_id::ModuleId, project::Project, state::{UnitKind, Units}};

trait Toolchain {
    fn command(&self, config: &ProjectConfig, action: &Action) -> Command;
}


#[derive(Debug)]
pub enum OcamlSourceKind { Impl, Intf }

#[derive(Debug)]
pub enum Action {
    CopyOcaml {
        module: ModuleId,
        source: PathBuf,
        kind: OcamlSourceKind,
    },
    GenerateGlue {
        module: ModuleId,
        submodules: Vec<ModuleId>,
    },
    GenerateEmptyIntf {
        module: ModuleId,
    },
    CompileGlue {
        module: ModuleId,
    },
    CompileIntf {
        module: ModuleId,
    },
    CompileImpl {
        module: ModuleId,
        has_intf: bool,
    },
    BuildLib {
        module: ModuleId,
    },
    LinkExe {
        main: ModuleId,
    }
}


impl Project<Units> {
    pub fn actions(&self) -> Vec<Action> {
        let mut actions = Vec::new();

        self.actions_copy(&mut actions);
        self.actions_precompile_glue(&mut actions);

        let mut visited = HashSet::new();
        for (id, _) in &self.state.0 {
            self.actions_compile(id, &mut visited, &mut actions);
        }

        actions.push(Action::BuildLib { module: self.config.root_module() });
        actions.push(Action::LinkExe { main: self.config.root_module().child("main") });

        actions
    }

    fn actions_copy(&self, actions: &mut Vec<Action>) {
        for (id, unit) in &self.state.0 {
            match &unit.kind {
                UnitKind::Module { impl_, intf_ } => {
                    actions.push(Action::CopyOcaml {
                        module: id.clone(),
                        source: impl_.clone(),
                        kind: OcamlSourceKind::Impl,
                    });

                    if let Some(intf_) = intf_ {
                        actions.push(Action::CopyOcaml {
                            module: id.clone(),
                            source: intf_.clone(),
                            kind: OcamlSourceKind::Intf,
                        });
                    }
                },
                UnitKind::Glue { submodules } => {
                    let submodules = submodules.clone();
                    actions.push(Action::GenerateGlue { module: id.clone(), submodules });
                },
                UnitKind::Main { impl_ } => {
                    actions.push(Action::CopyOcaml {
                        module: id.clone(),
                        source: impl_.clone(),
                        kind: OcamlSourceKind::Impl,
                    });

                    actions.push(Action::GenerateEmptyIntf { module: id.clone() });
                },
            }
        }
    }

    fn actions_precompile_glue(&self, actions: &mut Vec<Action>) {
        for (id, unit) in &self.state.0 {
            if let UnitKind::Glue { .. } = unit.kind {
                actions.push(Action::CompileGlue { module: id.clone() });
            }
        }
    }

    fn actions_compile<'s>(&'s self, id: &'s ModuleId, visited: &mut HashSet<&'s ModuleId>, actions: &mut Vec<Action>) {
        if visited.contains(id) {
            return;
        }
        visited.insert(id);
        
        let unit = &self.state.0[id];

        match &unit.kind {
            UnitKind::Module { impl_: _, intf_ } => {
                for dep in &unit.dependencies {
                    self.actions_compile(dep, visited, actions);
                }

                let has_intf = intf_.is_some();

                if intf_.is_some() {
                    actions.push(Action::CompileIntf { module: id.clone() });
                }

                actions.push(Action::CompileImpl { module: id.clone(), has_intf });
            },
            UnitKind::Glue { submodules } => {
                for sub in submodules {
                    self.actions_compile(sub, visited, actions);
                }
            },
            UnitKind::Main { .. } => {
                for dep in &unit.dependencies {
                    self.actions_compile(dep, visited, actions);
                }
                actions.push(Action::CompileIntf { module: id.clone() });
                actions.push(Action::CompileImpl { module: id.clone(), has_intf: true });
            },
        }
    }

    
}

// TODO: convert this mess into action generation + ocamlc backend

/*
impl Project<Units> {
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

        if let Some(id) = main_unit {
            self.compile_unit(id, &mut visited, &mut commands);
            let main_object_file = self.config.object_file(id, "cmo");

            let mut exec_file = self.config.object_root();
            exec_file.push(self.config.name.clone());
            exec_file.set_extension("bc");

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
*/