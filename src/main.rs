use std::{env, fs};

use crate::project::Project;
use crate::project::CompilationUnitKind as CUnitKind;

mod opam_file;
mod project;
mod utils;

fn main() {
    let mut args = env::args();
    let program = args.next().unwrap();
    let Some(project_root) = args.next()
        else { eprintln!("Usage: {program} <project directory>"); return; };

    let project_root = fs::canonicalize(&project_root).unwrap();

    let mut project = Project::new(project_root);

    project.walk_sources();
    project.build_glue();

    for (id, unit) in &project.units {
        println!("{}: {}", id.join("."), unit.file.strip_prefix(&project.root).unwrap().display());

        match &unit.kind {
            CUnitKind::ModuleGlue { submodules } => {
                println!("  => {}", submodules.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "))
            },
            CUnitKind::OcamlImpl => println!("  => ml"),
            CUnitKind::OcamlImplAndIntf { intf_file } =>
                //println!("  - {}", intf_file.display()),
                println!("  => ml, mli"),
        }

        println!("  <- {}", unit.dependencies.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
        println!("  -> {}", unit.dependents.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
    }
}