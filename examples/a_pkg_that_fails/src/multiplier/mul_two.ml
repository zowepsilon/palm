let mul_two x = (Mul_one.mul_one x) * 2

let mul_two_and_add_two x = List.hd [Adder.add_two (mul_two x)]