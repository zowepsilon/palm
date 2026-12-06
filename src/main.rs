use std::{env, fs};
use eros::{IntoAnyUnion, Result};

use crate::{actions::CommandFailed, config::ProjectConfig, project::Project};

mod actions;
mod toolchain;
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

    if let Err(e) = project.build(toolchain::Ocaml::new(toolchain::Runner::NATIVE)) {
        match e.narrow::<CommandFailed, _>() {
            Ok(_) => (),
            Err(e) => Err(e)?,
        }
    }

    Ok(())
}