use std::{collections::HashSet, iter, path::Path, process::Command};

/// Mimics the behavior of the OCaml compiler
/// for uppercasing UTF-8 characters.
/// 
/// Reference: <https://github.com/ocaml/ocaml/blob/5a8bec5d3a2e6c00920643a12ef83855eca31e42/utils/utf8_lexeme.ml#L117>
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

pub fn ocamldep(path: &Path, is_impl: bool) -> HashSet<String> {
    let output = Command::new("ocamldep")
        .arg("-modules")
        .arg("-one-line")
        .arg(if is_impl { "-impl" } else { "-intf" })
        .arg(path)
        .output()
        .expect("ocamldep was not found or failed");

    let mut output = String::from_utf8_lossy(&output.stdout).into_owned();
    output.pop();
    let parts= output.split(":").last();
    
    let mut parts = parts.into_iter().last().unwrap().split(' ');
    let _ = parts.next();

    parts.map(ToOwned::to_owned).collect()
}