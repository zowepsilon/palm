
use eros::{Result, IntoUnion};
use walkdir::WalkDir;

use crate::config::{ProjectConfig, SOURCE_FOLDER};
use crate::state::{DummyState, SourceFiles, Unit, Units};
use crate::utils;

#[derive(Debug)]
pub struct Project<State> {
    pub config: ProjectConfig,
    pub state: State,
}

impl Project<DummyState> {
    pub fn from_config(config: ProjectConfig) -> Project<DummyState> {
        Project { config, state: DummyState }
    }

    pub fn walk_sources(self) -> Result<Project<SourceFiles>, (walkdir::Error,)> {
        let mut source_root = self.config.root.clone();
        source_root.push(SOURCE_FOLDER);

        let walked: Vec<_> = WalkDir::new(&source_root)
            .into_iter()
            .collect::<std::result::Result<_, _>>()
            .union()?;

        // to remain deterministic
        //walked.sort_by_cached_key(|entry1| entry1.path().to_owned());

        let mut sources = SourceFiles(Default::default());
        
        for entry in walked {
            sources.add(&source_root, self.config.root_module(), entry);
        }

        Ok(Project { config: self.config, state: sources })
    }

}

impl Project<SourceFiles> {
    pub fn compute_dependencies(self) -> Project<Units> {
        let mut units = Units(Default::default());

        units.0.insert(self.config.root_module(), Unit::new_glue());

        for (id, source) in &self.state.0 {
            let Some(impl_file) = &source.impl_
                else { unreachable!("source module must have at least an implemntation") };

            if id.depth() == 1 && id.name() == "Main" {
                assert!(source.intf_.is_none(), "main module cannot have an interface file");
                units.0.insert(id.clone(), Unit::new_main(impl_file.clone()));

                // main module is not part of the root module
                // self.register(id.clone());

                units.register_dependency(id, &self.config.root_module());
                continue;
            } 

            units.0.insert(id.clone(), Unit::new_module(
                impl_file.clone(),
                source.intf_.clone()
            ));

            units.register(id.clone());
        }

        for (id, source) in &self.state.0 {
            let Some(impl_file) = &source.impl_
                else { unreachable!("source module must have at least an implemntation") };

            let mut deps = utils::ocamldep(impl_file, true);

            if let Some(intf_file) = &source.intf_ {
                deps.extend(utils::ocamldep(intf_file, false));
            }

            let resolved_deps: Vec<_> =
                deps.into_iter()
                    .filter_map(|referenced_name| {
                        // look for the module in the enclosing scopes, innermost first
                        let mut scope = id.parent();
                        while let Some(s) = scope {
                            let candidate = s.child(&referenced_name);
                            if units.0.contains_key(&candidate) {
                                return Some(candidate);
                            }
                            scope = s.parent();
                        }
                        None
                    }).collect();

            for dep in resolved_deps {
                units.register_dependency(id, &dep);
            }
            //println!("{id}: {}", resolved_deps.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "));
        }

        Project::<Units> {
            config: self.config,
            state: units,
        }
    }

}

impl Project<Units> {
    pub fn has_cycle(&self) -> bool {
        self.state.has_cycle(&self.config.root_module())
    }
}