use std::{collections::{BTreeMap, HashSet}, io};

use eros::ReshapeUnion;

use crate::{config::ProjectConfig, dependencies::{package::OpamPackageNotFound, state::GlobalState}, opam::{self, OpamParseError, Package, PackageName, PartialPackage}};

pub mod state;
pub mod package;

type ResolveErrors = (io::Error, url::ParseError, serde_json::Error, reqwest::Error, package::OpamPackageNotFound, opam::OpamParseError);

pub fn resolve(config: &ProjectConfig) -> eros::Result<Vec<Package>, ResolveErrors> {
    let state = GlobalState::read_from_disk().widen()?;

    let mut resolution = BTreeMap::new();
    for dep in &config.dependencies {
        choose_latest(&state, &mut resolution, dep.clone()).widen()?;
    }

    let resolution: BTreeMap<_, _> = resolution
        .iter()
        .map(|(name, partial)| (name, Package::from_partial(partial, &resolution)))
        .collect();

    let transitive_dependencies = sort_resolution(resolution).widen()?;

    Ok(transitive_dependencies)
}

fn choose_latest(state: &GlobalState, resolution: &mut BTreeMap<PackageName, PartialPackage>, dep: PackageName) -> eros::Result<(), (OpamParseError, io::Error, OpamPackageNotFound)> {
    if resolution.contains_key(&dep) {
        return Ok(());
    }
    let versions = state.get_package_versions(&dep).widen()?;
    let (latest, manifest_path) = versions.into_iter().rev().next().expect("version list is always nonempty");

    let package = PartialPackage::from_file(dep.clone(), latest.clone(), manifest_path).widen()?;
    resolution.insert(dep, package.clone());

    for clause in &package.dependency_constraints {
        for subdep in clause {
            choose_latest(state, resolution, subdep.package.clone())?;
        }
    }

    Ok(())
}

fn sort_resolution(resolution: BTreeMap<&PackageName, Package>) -> eros::Result<Vec<Package>, ()> {
    // TODO: detect dependency cycles
    fn sort_inner<'p>(name: &'p PackageName, resolution: &'p BTreeMap<&PackageName, Package>, visited: &mut HashSet<&'p PackageName>, out: &mut Vec<Package>) {
        if visited.contains(name) {
            return;
        }
        visited.insert(name);

        let package = resolution.get(name).unwrap();

        for dep in package.dependencies.keys() {
            sort_inner(dep, resolution, visited, out);
        }

        out.push(package.clone());
    }

    let mut out = Vec::new();
    let mut visited = HashSet::new();
    for name in resolution.keys() {
        sort_inner(name, &resolution, &mut visited, &mut out);
    }

    Ok(out)
}