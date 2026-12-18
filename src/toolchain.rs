use std::process::Command;

use crate::{actions::{Action, ActionError}, config::ProjectConfig, library::Libraries, utils};

use eros::{IntoUnion, Result};

/// The OCaml compiler to run, and the extensions of the files it produces.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Runner {
    program: &'static str,
    object_ext: &'static str,
    lib_ext: &'static str,
    pub exe_ext: &'static str,
}

impl Runner {
    pub const BYTECODE: Runner = Runner {
        program: "ocamlc",
        object_ext: "cmo",
        lib_ext: "cma",
        exe_ext: "bc",
    };

    // NOTE: `ocamlopt` also writes a `.o` next to each `.cmx`, and a `.a` next to the `.cmxa`.
    pub const NATIVE: Runner = Runner {
        program: "ocamlopt",
        object_ext: "cmx",
        lib_ext: "cmxa",
        exe_ext: "exe",
    };
}

#[derive(Debug)]
pub(crate) struct Toolchain {
    runner: Runner,
}

impl Toolchain {
    pub fn new(runner: Runner) -> Self {
        Toolchain { runner }
    }
}

impl Toolchain {
    pub fn run_action(&mut self, config: &ProjectConfig, libraries: &Libraries, action: Action) -> Result<(), ActionError> {
        let runner = self.runner;

        match action {
            Action::CopyOcaml { module, source, kind } => {
                let output   = config.source_file(&module, kind.ext());
                config.copy_file_and_prepend_line_directive(&source, &output).union()?;
            },
            Action::GenerateGlue { module, submodules } => {
                let output = config.source_file(&module, "ml-glue");

                let glue = submodules
                    .iter()
                    .map(|sub| format!("module {} = {}\n", sub.name(), sub.mangled()))
                    .collect::<Vec<_>>().concat();

                utils::write_to_file(&output, &glue).union()?;
            },
            Action::GenerateEmptyIntf { module } => {
                let output = config.source_file(&module, "mli");
                utils::write_to_file(&output, "").union()?;
            },
            Action::CompileGlue { module } => {
                let input = config.source_file(&module, "ml-glue");
                let output = config.object_file(&module, runner.object_ext);

                let mut cmd = Command::new(runner.program);
                cmd
                    .arg("-nopervasives")
                    .arg("-nostdlib")
                    .arg("-no-alias-deps")
                    .arg("-opaque")
                    .arg("-w")
                    .arg("-49")
                    .arg("-c")
                    .arg("-o")
                    .arg(output)
                    .arg("-impl")
                    .arg(input);

                utils::execute_command(cmd, config.debug)?;
            },
            Action::CompileIntf { module } => {
                let input = config.source_file(&module, "mli");
                let output = config.object_file(&module, "cmi");

                let mut cmd = Command::new(runner.program);
                cmd
                    .arg("-no-alias-deps")
                    .arg("-opaque")
                    .arg("-c")
                    .args(libraries.external_includes())
                    .arg("-I")
                    .arg(&config.object_root())
                    .args(module.ancestors().flat_map(|ancestor| ["-open".to_string(), ancestor.mangled()]))
                    .arg("-o")
                    .arg(output)
                    .arg("-intf")
                    .arg(input);

                utils::execute_command(cmd, config.debug)?;
            },
            Action::CompileImpl { module, has_intf } => {
                let input = config.source_file(&module, "ml");
                let output = config.object_file(&module, runner.object_ext);


                let mut cmd = Command::new(runner.program);
                cmd
                    .arg("-no-alias-deps")
                    .arg("-opaque")
                    .arg("-c")
                    .args(libraries.external_includes())
                    .arg("-I")
                    .arg(&config.object_root());

                // https://github.com/ocaml/dune/blob/55b12ccc0c838754c17df67827b21066fbbca9dd/src/dune_rules/module_compilation.ml#L4
                if has_intf { cmd.arg("-intf-suffix").arg(".ml"); }

                cmd
                    .args(module.ancestors().flat_map(|ancestor| ["-open".to_string(), ancestor.mangled()]))
                    .arg("-o")
                    .arg(output)
                    .arg("-impl")
                    .arg(input);

                utils::execute_command(cmd, config.debug)?;
            },
            Action::BuildLib { module, objects } => {
                let output = config.object_file(&module, runner.lib_ext);
                let mut cmd = Command::new(runner.program);
                cmd
                    .arg("-a")
                    .arg("-o")
                    .arg(&output)
                    .args(objects.iter().map(|id| config.object_file(id, runner.object_ext)));

                utils::execute_command(cmd, config.debug)?;
            },
            Action::LinkExe { main, lib } => {
                let main_object = config.object_file(&main, runner.object_ext);
                let lib_object = config.object_file(&lib, runner.lib_ext);
                let output = config.executable_file(runner.exe_ext);

                let mut cmd = Command::new(runner.program);
                cmd
                    .arg("-o")
                    .arg(&output)
                    .args(libraries.libraries.iter().flat_map(|(_, lib)| &lib.archives))
                    .arg(&lib_object)
                    .arg(&main_object);

                utils::execute_command(cmd, config.debug)?;
            },
        }

        Ok(())
    }
}
