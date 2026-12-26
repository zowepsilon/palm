use std::{collections::BTreeMap, fs, io::{self, ErrorKind::NotFound}, path::PathBuf};

use eros::{IntoUnion, Result};
use thiserror::Error;

use crate::{dependencies::state::{GlobalState, PALM_STATE_DIR, REPO_STATE_SUBDIR}, opam::Package};
use crate::opam::version::OpamVersion;

#[derive(Debug, Clone, Error)]
#[error("package `{0}` was not found")]
pub struct OpamPackageNotFound(String);

impl GlobalState {
    pub fn get_package_versions(&self, name: &str) -> Result<BTreeMap<OpamVersion, PathBuf>, (OpamPackageNotFound, io::Error)> {
        let mut versions = BTreeMap::new();

        let mut path = PALM_STATE_DIR.join(REPO_STATE_SUBDIR);
        for repo in &self.repos {
            path.push(&repo.name);
            path.push("packages");
            path.push(&name);

            match fs::read_dir(&path) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry.union()?;
                        let Ok(subdir) = entry.file_name().into_string()
                            else { continue };
                        let opam_file = path.join(&subdir).join("opam");
                        if !fs::exists(&opam_file).union()? { continue };

                        let Some((_name, version)) = subdir.split_once('.')
                            else { continue; };
                        versions.insert(OpamVersion(version.to_string()), opam_file);
                    }
                },
                Err(e) if e.kind() == NotFound => (),
                Err(e) => return Err(e).union(),
            }

            path.pop();
            path.pop();
            path.pop();
        }

        if versions.is_empty() {
            return Err(OpamPackageNotFound(name.to_string())).union();
        }

        Ok(versions)
    }
}

impl Package {
    fn build(&self) {
        
    }
}