let () =
  match Yaml.of_string "name: palm\nkind: tree" with
  | Ok yaml -> print_string (Yaml.to_string yaml)
  | Error message -> prerr_endline message
