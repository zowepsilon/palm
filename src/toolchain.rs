use std::process::Command;

use crate::{actions::{Action, ActionError, CommandFailed, Toolchain}, config::ProjectConfig, utils};

use eros::{IntoUnion, Result};

#[derive(Default)]
pub(crate) struct ByteCode;

impl Toolchain for ByteCode {
    fn run_action(&mut self, config: &ProjectConfig, action: Action) -> Result<(), ActionError> {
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
                let output = config.object_file(&module, "cmo");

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
                    .arg(output)
                    .arg("-impl")
                    .arg(input);

                execute_command(cmd)?;
            },
            Action::CompileIntf { module } => {
                let input = config.source_file(&module, "mli");
                let output = config.object_file(&module, "cmi");

                let mut cmd = Command::new("ocamlc");
                cmd
                    .arg("-no-alias-deps")
                    .arg("-opaque")
                    .arg("-c")
                    .arg("-I")
                    .arg(&config.object_root())
                    .args(module.ancestors().flat_map(|ancestor| ["-open".to_string(), ancestor.mangled()]))
                    .arg("-o")
                    .arg(output)
                    .arg("-intf")
                    .arg(input);

                execute_command(cmd)?;
            },
            Action::CompileImpl { module, has_intf } => {
                let input = config.source_file(&module, "ml");
                let output = config.object_file(&module, "cmo");

                let mut cmd = Command::new("ocamlc");
                cmd
                    .arg("-no-alias-deps")
                    .arg("-opaque")
                    .arg("-c")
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

                execute_command(cmd)?;
            },
            Action::BuildLib { module, objects } => {
                let output = config.object_file(&module, "cma");
                let mut cmd = Command::new("ocamlc");
                cmd
                    .arg("-a")
                    .arg("-o")
                    .arg(&output)
                    .args(objects.iter().map(|id| config.object_file(id, "cmo")));

                execute_command(cmd)?;
            },
            Action::LinkExe { main, lib } => {
                let main_object = config.object_file(&main, "cmo");
                let lib_object = config.object_file(&lib, "cma");
                let output = config.executable_file("bc");

                let mut cmd = Command::new("ocamlc");
                cmd
                    .arg("-o")
                    .arg(&output)
                    .arg(&lib_object)
                    .arg(&main_object);

                execute_command(cmd)?;
            },
        }

        Ok(())
    }
}

fn execute_command(mut cmd: Command) -> Result<(), ActionError> {
    let status = cmd.status().union()?;

    if !status.success() {
        return Err(CommandFailed(cmd, status)).union()
    }

    Ok(())
}