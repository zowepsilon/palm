ocamlopt
    -nopervasives
    -nostdlib
    -no-alias-deps
    -opaque
    -w -49
    -c
    -o .palm/obj/Dependency_miniyaml.cmx
    -impl .palm/src/Dependency_miniyaml.ml-glue
    
ocamlopt
    -no-alias-deps
    -opaque
    -c
    -I dep/lib/miniyaml
    -I .palm/obj
    -open Dependency_miniyaml
    -o .palm/obj/Dependency_miniyaml__Main.cmi
    -intf .palm/src/Dependency_miniyaml__Main.mli
    
ocamlopt
    -no-alias-deps
    -opaque
    -c
    -I dep/lib/miniyaml
    -I .palm/obj
    -intf-suffix .ml
    -open Dependency_miniyaml
    -o .palm/obj/Dependency_miniyaml__Main.cmx
    -impl .palm/src/Dependency_miniyaml__Main.ml
    
ocamlopt
    -a
    -o .palm/obj/Dependency_miniyaml.cmxa
    
ocamlopt
    -o .palm/obj/dependency_miniyaml.exe
    dep/lib/miniyaml/yaml.cmxa
    .palm/obj/Dependency_miniyaml.cmxa
    .palm/obj/Dependency_miniyaml__Main.cmx
    
