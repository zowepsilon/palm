use std::iter;

/// Mimics the behavior of the OCaml compiler
/// for uppercasing module names
/// Reference: https://github.com/ocaml/ocaml/blob/5a8bec5d3a2e6c00920643a12ef83855eca31e42/utils/utf8_lexeme.ml#L117
fn ocaml_uppercase(c: char) -> char {
    match c {
        'à' => 'À',
        'á' => 'Á',
        'â' => 'Â',
        'ã' => 'Ã',
        'ä' => 'Ä',
        'å' => 'Å',
        'æ' => 'Æ',
        'ç' => 'Ç',
        'è' => 'È',
        'é' => 'É',
        'ê' => 'Ê',
        'ë' => 'Ë',
        'ì' => 'Ì',
        'í' => 'Í',
        'î' => 'Î',
        'ï' => 'Ï',
        'ð' => 'Ð',
        'ñ' => 'Ñ',
        'ò' => 'Ò',
        'ó' => 'Ó',
        'ô' => 'Ô',
        'õ' => 'Õ',
        'ö' => 'Ö',
        'ø' => 'Ø',
        'ù' => 'Ù',
        'ú' => 'Ú',
        'û' => 'Û',
        'ü' => 'Ü',
        'ý' => 'Ý',
        'þ' => 'Þ',
        'š' => 'Š',
        'ž' => 'Ž',
        'œ' => 'Œ',
        'ÿ' => 'Ÿ',
        'ß' => 'ẞ',
        c => c.to_ascii_uppercase()
    }
}

pub fn ocaml_capitalize(name: &str) -> String {
    let mut chars = name.chars();

    let first = chars.next().unwrap();
    let first = ocaml_uppercase(first);

    iter::once(first).chain(chars).collect()
}