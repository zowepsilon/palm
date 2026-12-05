use std::{env, fs};
use eros::{IntoAnyUnion, Result, bail};

use crate::{config::ProjectConfig, project::Project};

mod config;
mod module_id;
mod opam_file;
mod project;
mod state;
mod utils;

fn main() -> Result<()> {
    let mut args = env::args();
    let program = args.next().unwrap();
    let Some(project_root) = args.next()
        else { eprintln!("Usage: {program} <project directory>"); return Ok(()); };

    let project_root = fs::canonicalize(&project_root).any_union()?;

    let config = ProjectConfig::from_root(project_root).any_union()?;

    let project = Project::from_config(config);
    let project =  project.walk_sources().any_union()?;
    let project = project.compute_dependencies();

    if project.has_cycle() {
        panic!("dependency cycle detected");
    }

    project.config.init_build_folder();
    let mut project = project.preprocess_units().any_union()?;
    let mut cmds = project.compile_units();

    //for (_, out) in &cmds {
    //    println!("{}", out.display());
    //}

    let mut ok = true;
    for (c, _) in &mut cmds {
        let status = c.status().unwrap();

        if !status.success() {
            ok = false;
            println!("{}\n  {}", c.get_program().display(), c.get_args().map(|x| x.display().to_string()).collect::<Vec<String>>().join("\n  "));
            break;
        }
    }

    if ok {
        let full_path_binary = cmds.last().unwrap().1.clone();
        let binary = full_path_binary.strip_prefix(project.config.root).unwrap();
        println!("Built `{}` successfully to {}!", project.config.name, binary.display());

        Ok(())
    } else {
        bail!("a command failed")
    }

}