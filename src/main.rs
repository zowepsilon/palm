use std::{env, fs};
use eros::{IntoAnyUnion, Result, bail};

use crate::{config::ProjectConfig, project::Project};

mod actions;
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

    let actions = project.actions();
    project.config.init_build_folder();
    //for (_, out) in &cmds {
    //    println!("{}", out.display());
    //}

    for a in actions {
        println!("{a:?}");
    }

    Ok(())
}