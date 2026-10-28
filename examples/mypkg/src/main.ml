(* maybe implicit using -open flag? *)

let () =
  print_string "(3 * 2) + 2 = ";
  print_int (Adder.add_two (Multiplier.Mul_two.mul_two 3));
  print_newline ()