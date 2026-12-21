# Notes
- module capitalization
    - https://github.com/ocaml/ocaml/blob/5a8bec5d3a2e6c00920643a12ef83855eca31e42/utils/utf8_lexeme.ml#L244
    - https://ocaml.org/manual/5.5/lex.html#capitalized-ident
- `Reqwest::blocking::Client::head -> RequestBuilder::header(reqwest::header::ETAG, ...)`
- https://opam.ocaml.org/index.tar.gz
- the official repo and rocq-released are essentially the only repo you'll ever use

# TODO
- [ ] parse correctly opam files, not supporting the files/ subdirectory should be ok for now as no package inside the official repo uses it

# Roadmap
- [x] find how to build ocaml modules, link with external librairies, etc.
- [x] automatic glue code generation for submodules, instead of Foo__bar
- [x] cargo-like cli/configuration
- [ ] incremental compilation while keeping warnings
- [ ] integration with opam package repositories
- [ ] do not depend on any external ocaml toolchain
- [ ] seemless interface with opam/automatic generation of opam files for publishing
- [ ] ocamllex/menhir support
- [ ] ppxlib support