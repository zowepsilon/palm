# Notes
- module capitalization
    - https://github.com/ocaml/ocaml/blob/5a8bec5d3a2e6c00920643a12ef83855eca31e42/utils/utf8_lexeme.ml#L244
    - https://ocaml.org/manual/5.5/lex.html#capitalized-ident
- `Reqwest::blocking::Client::head -> RequestBuilder::header(reqwest::header::ETAG, ...)`

# TODO
- integration with opam package repositories
- incremental compilation while keeping warnings
- automatic glue code generation for submodules, instead of Foo__bar
- seemless interface with opam/automatic generation of opam files for publishing
- unified notion of package for package management and build system
- fully local build?
- cargo-like cli/configuration
- ocamllex/menhir support
- rocq support?? (see https://dune.readthedocs.io/en/stable/rocq.html)

- TODO: find how to build ocaml modules, link with external librairies, etc.
- https://opam.ocaml.org/index.tar.gz
- parse correctly opam files, not supporting the files/ subdirectory should be ok for now as no package inside the official repo uses it
- note: the official repo and rocq-released are essentially the only repo you'll ever use