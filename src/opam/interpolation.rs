use std::collections::HashMap;

use crate::opam::evaluation::Value;

/// A variable reference: `var`, `pkg:var`, `_:var`, `a+b:var`, `var?if-true:if-false`...
struct VarRef<'a> {
    /// empty for a global variable
    packages: Vec<&'a str>,
    var: &'a str,
    /// `?if-true:if-false`
    converter: Option<(&'a str, &'a str)>,
}

impl<'a> VarRef<'a> {
    /// <https://github.com/ocaml/opam/blob/2.6.1/src/format/opamTypesBase.ml#L178>
    fn parse(s: &'a str) -> Self {
        let names = |s: &'a str| s.split('+').filter(|name| !name.is_empty()).collect();

        let Some((head, last)) = s.rsplit_once(':') else {
            return VarRef { packages: vec![], var: s, converter: None };
        };

        match head.rsplit_once('?') {
            None => VarRef { packages: names(head), var: last, converter: None },
            // `?pkg:var:` is `pkg:var`, but allows `+` in the package name
            Some(("", head)) => match head.rsplit_once(':') {
                None => VarRef { packages: vec![], var: last, converter: None },
                Some((package, var)) => VarRef { packages: vec![package], var, converter: None },
            },
            Some((head, if_true)) => {
                let (packages, var) = match head.rsplit_once(':') {
                    None => (vec![], head),
                    Some((packages, var)) => (names(packages), var),
                };

                VarRef { packages, var, converter: Some((if_true, last)) }
            },
        }
    }
}

/// Value of a variable reference, `None` if undefined.
/// Package variables are stored in `env` as `pkg:var` and `_:var`.
/// <https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFilter.ml#L194>
pub(super) fn resolve(var_ref: &str, env: &HashMap<String, Value>, partial: bool) -> Option<Value> {
    let VarRef { packages, mut var, mut converter } = VarRef::parse(var_ref);

    if !packages.is_empty() && var == "enable" && converter.is_none() {
        var = "installed";
        converter = Some(("enable", "disable"));
    }

    let get = |key: &str| env
        .get(key)
        .filter(|value| !matches!(value, Value::Undefined(_)))
        .cloned();
    let as_bool = |value: &Value| match value {
        Value::List(values) if let [value] = &**values => value.cast_to_bool(),
        value => value.cast_to_bool(),
    };

    let value = match &*packages {
        [] => get(var),
        [package] => get(&format!("{package}:{var}")),
        // conjunction: false wins over undefined
        packages => {
            let mut all = Some(true);

            for package in packages {
                match get(&format!("{package}:{var}")) {
                    Some(Value::Bool(true)) => (),
                    value => all = value.as_ref().and_then(as_bool),
                }
                if all == Some(false) {
                    break;
                }
            }

            all.map(Value::Bool)
        },
    };

    let Some((if_true, if_false)) = converter else { return value };

    match value.as_ref().and_then(as_bool) {
        Some(true) => Some(if_true.into()),
        None if partial => value,
        Some(false) | None => Some(if_false.into()),
    }
}

/// Replaces the `%{var}%` of a string by their value, and `%%` by `%`.
/// Undefined variables give an empty string, or make the whole string
/// undefined in a partial evaluation.
/// <https://github.com/ocaml/opam/blob/2.6.1/src/format/opamFilter.ml#L388>
pub(super) fn interpolate(s: &str, env: &HashMap<String, Value>, partial: bool) -> Value {
    // even in a partial evaluation, opam starts with a regular expansion:
    // an undefined `x` makes `%{x}%` undefined, but `%{x?a:b}%` is already `b`
    match expand(s, env, false) {
        (_, true) if partial => {
            let (residual, _) = expand(s, env, true);
            Value::Undefined(Some(Box::new(Value::Str(residual))))
        },
        (expanded, _) => Value::Str(expanded),
    }
}

/// Returns the expanded string, and whether it contains an undefined variable.
/// A residual is meant to be expanded again: undefined variables are kept, `%` are escaped
fn expand(s: &str, env: &HashMap<String, Value>, residual: bool) -> (String, bool) {
    let mut expanded = String::with_capacity(s.len());
    let mut has_undefined = false;
    let mut rest = s;

    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        rest = &rest[start..];

        if let Some(after) = rest.strip_prefix("%%") {
            expanded.push_str(if residual { "%%" } else { "%" });
            rest = after;
        } else if let Some(after) = rest.strip_prefix("%{") {
            let line = after.split('\n').next().unwrap_or(after);

            let Some(end) = line.find("}%") else {
                // unclosed: the rest of the line is kept as is
                expanded.push_str("%{");
                expanded.push_str(line);
                rest = &after[line.len()..];
                continue;
            };
            let var_ref = &line[..end];

            match resolve(var_ref, env, residual).and_then(|value| value.cast_to_string()) {
                Some(value) if residual => expanded.push_str(&value.replace('%', "%%")),
                Some(value) => expanded.push_str(&value),
                None => {
                    has_undefined = true;
                    if residual {
                        expanded.push_str(&format!("%{{{var_ref}}}%"));
                    }
                },
            }
            rest = &after[end + "}%".len()..];
        } else {
            expanded.push('%');
            rest = &rest[1..];
        }
    }
    expanded.push_str(rest);

    (expanded, has_undefined)
}
