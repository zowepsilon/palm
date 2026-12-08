use std::{collections::HashSet, io, path::PathBuf, process::{Command, ExitStatus}};

use thiserror::Error;
use eros::{IntoUnion, Result};

use crate::{library::Libraries, module_id::ModuleId, project::Project, state::{UnitKind, Units}, toolchain::{Runner, Toolchain}};

#[derive(Error, Debug)]
#[error("command `{:?}` exited ({})", self.0, self.1)]
pub struct CommandFailed(pub Command, pub ExitStatus);

pub type ActionError = (io::Error, CommandFailed);

#[derive(Debug)]
pub enum OcamlSourceKind { Impl, Intf }

impl OcamlSourceKind {
    pub fn ext(self) -> &'static str {
        match self {
            OcamlSourceKind::Impl => "ml",
            OcamlSourceKind::Intf => "mli",
        }
    }
}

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
        objects: Vec<ModuleId>,
    },
    LinkExe {
        main: ModuleId,
        lib: ModuleId,
    }
}


impl Project<Units> {
    fn actions(&self) -> Vec<Action> {
        let mut actions = Vec::new();

        self.actions_copy(&mut actions);
        self.actions_precompile_glue(&mut actions);

        let mut objects = Vec::new();
        let mut visited = HashSet::new();
        for (id, _) in &self.state.0 {
            self.actions_compile(id, &mut visited, &mut actions, &mut objects);
        }

        actions.push(Action::BuildLib { module: self.config.root_module(), objects });

        let main = self.config.root_module().child("main");
        if self.state.0.contains_key(&main) {
            actions.push(Action::LinkExe {
                main,
                lib: self.config.root_module(),
            });
        }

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

    fn actions_compile<'s>(&'s self, id: &'s ModuleId, visited: &mut HashSet<&'s ModuleId>, actions: &mut Vec<Action>, objects: &mut Vec<ModuleId>) {
        if visited.contains(id) {
            return;
        }
        visited.insert(id);
        
        let unit = &self.state.0[id];

        match &unit.kind {
            UnitKind::Module { impl_: _, intf_ } => {
                for dep in &unit.dependencies {
                    self.actions_compile(dep, visited, actions, objects);
                }

                let has_intf = intf_.is_some();

                if intf_.is_some() {
                    actions.push(Action::CompileIntf { module: id.clone() });
                }

                actions.push(Action::CompileImpl { module: id.clone(), has_intf });
                objects.push(id.clone());
            },
            UnitKind::Glue { submodules } => {
                for sub in submodules {
                    self.actions_compile(sub, visited, actions, objects);
                }
            },
            UnitKind::Main { .. } => {
                for dep in &unit.dependencies {
                    self.actions_compile(dep, visited, actions, objects);
                }
                actions.push(Action::CompileIntf { module: id.clone() });
                actions.push(Action::CompileImpl { module: id.clone(), has_intf: true });
            },
        }
    }

    pub fn build(&self, libraries: Libraries) -> Result<(), ActionError> {
        let runner = if self.config.release { Runner::NATIVE } else { Runner::BYTECODE };
        let mut toolchain = Toolchain::new(runner);
        let actions = self.actions();
        self.config.create_state().union()?;

        for a in actions {
            toolchain.run_action(&self.config, &libraries, a)?;
        }

        Ok(())
    }
}