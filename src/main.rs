use std::{fs, path::PathBuf, process};
use eros::{IntoAnyUnion, Result};
use clap::{CommandFactory, Parser, Subcommand};

use crate::{actions::CommandFailed, config::ProjectConfig, dependencies::state::GlobalState};

mod actions;
mod toolchain;
mod config;
mod dependencies;
mod library;
mod meta;
mod module_id;
mod opam;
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
        /// Print debug info such as commands run
        #[arg(long)]
        debug: bool,
    },
    /// Build and run your project
    Run {
        /// Use native-code compilation
        #[arg(short, long)]
        release: bool,
        /// Delete the .palm state directory first
        #[arg(long)]
        clean: bool,
        /// Print debug info such as commands run
        #[arg(long)]
        debug: bool,
    },
    /// Update package repositories if needed
    Refresh {
        /// Redownload repositories without checking if they have changed
        #[arg(short, long)]
        force: bool,
    },
}

fn config_from_args(root: &Option<PathBuf>, release: bool, clean: bool, debug: bool) -> Result<ProjectConfig> {
    let mut ret = match root {
        None => {
            let project_root = fs::canonicalize(".").any_union()?;
            ProjectConfig::from_root(project_root).any_union()?
        },
        Some(root) => {
            let project_root = fs::canonicalize(root).any_union()?;
            ProjectConfig::from_root_exact(project_root).any_union()?
        }
    };

    ret.release = release;
    ret.debug = debug;

    if clean {
        ret.clean()?;
    }

    Ok(ret)
}

fn main() -> Result<()> {
    let args = Cli::parse();

    match &args.command {
        Some(Commands::Clean) => {
            let _ = config_from_args(&args.root, false, true, false)?;
        },
        Some(Commands::Build { release, clean, debug }) => {
            let config = config_from_args(&args.root, *release, *clean, *debug)?;

            if let Err(e) = config.build() {
                match e.narrow::<CommandFailed, _>() {
                    Ok(_) => (),
                    Err(e) => Err(e)?,
                }
            }
        },
        Some(Commands::Run { release, clean, debug }) => {
            let config = config_from_args(&args.root, *release, *clean, *debug)?;

            let config = match config.build() {
                Ok(config) => Some(config),
                Err(e) => {
                    match e.narrow::<CommandFailed, _>() {
                        Ok(_) => None,
                        Err(e) => Err(e)?,
                    }
                },
            };

            if let Some(config) = config {
                process::Command::new(
                    config.executable_file(config.runner().exe_ext)
                ).status().any_union()?;
            }
        },
        Some(Commands::Refresh { force }) => {
            let mut state = GlobalState::read_from_disk().any_union()?;
            state.refetch_repos(*force).any_union()?;
            state.save_to_disk().any_union()?;
        },
        None => Cli::command().print_help().any_union()?,
    }

    Ok(())
}