use std::collections::HashSet;
use std::{env, fs};

use crate::project::Project;

mod opam_file;
mod project;
mod utils;

fn dependency_graph(project: &Project) {
    for (id, unit) in &project.units {
        println!("{}", id.join("."));

        //match &unit.kind {
        //    CUnitKind::ModuleGlue { submodules } => {
        //        println!("  glue: {}", submodules.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "))
        //    },
        //    CUnitKind::OcamlImpl => println!("  ml"),
        //    CUnitKind::OcamlImplAndIntf { intf_file } =>
        //        println!("  ml, mli: {}", intf_file.display()),
        //}

        println!("  dependencies: {}", unit.dependencies.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
        println!("  dependents: {}", unit.dependents.iter().map(|x| x.join(".")).collect::<Vec<String>>().join(", "));
    }
}

#[allow(dead_code)]
fn build_order<'p>(project: &'p Project, visited: &mut HashSet<project::IdRef<'p>>, id: project::IdRef<'p>) {
    if visited.contains(id) {
        return;
    }

    visited.insert(id);

    let unit = &project.units[id];

    for dep in &unit.dependencies {
        build_order(project, visited, dep);
    }

    println!("{}", id.join("."));

    //match &unit.kind {
    //    CUnitKind::ModuleGlue { submodules } => {
    //    },
    //    CUnitKind::OcamlImpl => todo!(),
    //    CUnitKind::OcamlImplAndIntf { intf_file } => todo!(),
    //}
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

    if project.has_cycle() {
        panic!("dependency cycle detected");
    }

    project.init_build_folder();    
    project.preprocess_units();
    let mut cmds = project.compile_units();

    //for (_, out) in &cmds {
    //    println!("{}", out.display());
    //}

    let mut ok_were_done = false;
    for (c, _) in &mut cmds {
        if ok_were_done { continue; }

        let output = c.output().unwrap();
        if !output.stderr.is_empty() {
            ok_were_done = true;
            println!("{}\n  {}", c.get_program().display(), c.get_args().map(|x| format!("{}", x.display())).collect::<Vec<String>>().join("\n  "));
            println!("{}", String::from_utf8_lossy(&output.stderr));
            println!("---------/!\\-- BUILD UNSUCESSFUL.");
        }
    }

    if ok_were_done {
        println!("Built `{}` unsuccessfully...", project.config.name);
        dependency_graph(&project);
    } else {
        let binary = cmds.last().unwrap().1.clone();
        println!("Built `{}` successfully to {}!", project.config.name, binary.display());
    }

    //let pkg_name = utils::ocaml_capitalize(&project.name);
    //dependency_graph(&project);
    //build_order(&project, &mut HashSet::new(), &[pkg_name]);
}