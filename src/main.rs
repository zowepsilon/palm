use std::collections::HashSet;
use std::{env, fs};

use crate::project::Project;
use crate::project::CompilationUnitKind as CUnitKind;

mod opam_file;
mod project;
mod utils;

#[allow(dead_code)]
fn dependency_graph(project: &Project) {
    for (id, unit) in &project.units {
        println!("{}: {}", id.join("."), unit.file.display());

        match &unit.kind {
            CUnitKind::ModuleGlue { submodules } => {
                println!("  glue: {}", submodules.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "))
            },
            CUnitKind::OcamlImpl => println!("  ml"),
            CUnitKind::OcamlImplAndIntf { intf_file } =>
                println!("  ml, mli: {}", intf_file.display()),
        }

        println!("  dependencies: {}", unit.dependencies.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
        println!("  dependents: {}", unit.dependents.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
    }
}

#[allow(dead_code)]
fn build_order<'p, 'v>(project: &'p Project, visited: &'v mut HashSet<project::IdRef<'p>>, id: project::IdRef<'p>) {
    if visited.contains(id) {
        return;
    }

    visited.insert(id);

    let unit = &project.units[id];

    for dep in &unit.dependencies {
        build_order(project, visited, dep);
    }

    println!("{}", id.join("."));

    // match &unit.kind {
    //     CUnitKind::ModuleGlue { submodules } => {
    //     },
    //     CUnitKind::OcamlImpl => todo!(),
    //     CUnitKind::OcamlImplAndIntf { intf_file } => todo!(),
    // }
}

fn main() {
    let mut args = env::args();
    let program = args.next().unwrap();
    let Some(project_root) = args.next()
        else { eprintln!("Usage: {program} <project directory>"); return; };

    let project_root = fs::canonicalize(&project_root).unwrap();

    let mut project = Project::new(project_root);

    project.walk_sources();
    project.build_glue();
    project.build_dep_with_ocamldep();

    let pkg_name = utils::ocaml_capitalize(&project.name);
    //dependency_graph(&project);
    build_order(&project, &mut HashSet::new(), &[pkg_name]);
}