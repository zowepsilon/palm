use std::{fs, path::PathBuf, process};
use eros::{IntoAnyUnion, Result};
use clap::{CommandFactory, Parser, Subcommand};

use crate::{actions::CommandFailed, config::ProjectConfig, toolchain::{Ocaml, Runner}};

mod actions;
mod toolchain;
mod config;
mod module_id;
mod opam_file;
mod project;
mod state;
mod utils;

#[derive(Parser)]
struct Cli {
    #[arg(long)]
    root: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Delete the .palm state directory
    Clean,
    /// Build your project
    Build {
        /// Use native-code compilation
        #[arg(short, long)]
        release: bool,
        /// Delete the .palm state directory first
        #[arg(long)]
        clean: bool,
    },
    /// Build and run your project
    Run {
        /// Use native-code compilation
        #[arg(short, long)]
        release: bool,
        /// Delete the .palm state directory first
        #[arg(long)]
        clean: bool,
    }
}

fn main() -> Result<()> {
    let args = Cli::parse();

    let config =
        match &args.root {
            None => {
                let project_root = fs::canonicalize(".").any_union()?;
                ProjectConfig::from_root(project_root).any_union()?
            },
            Some(root) => {
                let project_root = fs::canonicalize(root).any_union()?;
                ProjectConfig::from_root_exact(project_root).any_union()?
            }
        };
    match &args.command {
        Some(Commands::Clean) => {
            config.clean()?;
        },
        Some(Commands::Build { release, clean }) => {
            if *clean { config.clean()?; }

            let runner = if *release { Runner::NATIVE } else { Runner::BYTECODE };
            if let Err(e) = config.build(Ocaml::new(runner)) {
                match e.narrow::<CommandFailed, _>() {
                    Ok(_) => (),
                    Err(e) => Err(e)?,
                }
            }
        },
        Some(Commands::Run { release, clean }) => {
            if *clean { config.clean()?; }

            let runner = if *release { Runner::NATIVE } else { Runner::BYTECODE };
            let config = match config.build(Ocaml::new(runner)) {
                Ok(config) => Some(config),
                Err(e) => {
                    match e.narrow::<CommandFailed, _>() {
                        Ok(_) => None,
                        Err(e) => Err(e)?,
                    }
                },
            };

            if let Some(config) = config {
                process::Command::new(config.executable_file(runner.exe_ext))
                    .status().any_union()?;
            }
        },
        None => {
            Cli::command().print_help().any_union()?;
        },
    };



    Ok(())
}