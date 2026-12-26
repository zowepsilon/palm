# Palm

A work-in-progress build system & package manager for OCaml, inspired by cargo.
Its goal is to provide the best developer experience possible while remaining interoperable with existing tools.

## Installation

To build:
```shell
cargo build --release
```

You can then put `./target/release/palm` in your project root.

## Usage

```shell
palm run            # build and run your project, bytecode
palm run --release  # build and run your project, native
palm build          # build your project, same options as run
palm clean          # delete the .palm state directory
palm refresh        # force redownloading package repositories
palm help           # see usage for more options
```

Project structure (a template can be found in [examples/new](examples/new)):
```
├── palm.toml <--- project config
└── src
    ├── adder.ml
    └── main.ml <--- program entrypoint
```