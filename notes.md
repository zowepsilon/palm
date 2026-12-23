# Notes
...

# TODO
- find transitive dependencies
- automatically build dependencies
- set PATH and OPAM_SWITCH_PREFIX
- make palm self-contained, vendor ocaml and other essential packages

# Roadmap
- [x] find how to build ocaml modules, link with external librairies, etc.
- [x] automatic glue code generation for submodules, instead of Foo__bar
- [x] cargo-like cli/configuration
- [ ] integration with opam package repositories
- [ ] incremental compilation while keeping warnings
- [ ] do not depend on any external ocaml toolchain
- [ ] seemless interface with opam/automatic generation of opam eiles for publishing
- [ ] ocamllex/menhir support
- [ ] ppxlib support