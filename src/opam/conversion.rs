use crate::opam::{AtomFilter, CnfFilter, FilterCmp, ast::Value, version::OpamVersion};

impl Value {
    pub(super) fn to_filter(&self, package: &str) -> CnfFilter {
        use Value::*;
        match self {
            Str(package) if !package.is_empty() => vec![vec![AtomFilter { package: package.clone(), constraint: None }]],
            Option(package, filter)
                if let Str(package) = &**package => filter.to_filter(package),
            UnOp(op, version)
                    if let Str(version) = &**version
                    && let Some(cmp) = FilterCmp::from_op(&op)
                    && !package.is_empty() => {
                vec![vec![AtomFilter {
                    package: package.to_string(),
                    constraint: Some((cmp, OpamVersion(version.clone())))
                }]]
            },
            BinOp(op, left, right) if op == "&" => {
                let mut filter = left.to_filter(package);
                filter.extend(right.to_filter(package));
                filter
            },
            BinOp(op, left, right) if op == "|" => {
                let left = left.to_filter(package);
                let right = right.to_filter(package);
                // (a & b) | (c & d) = (a | c) & (a | d) & (b | c) & (b | d)
                left.iter()
                    .flat_map(|l| right.iter().map(move |r| [&l[..], &r[..]].concat()))
                    .collect()
            },
            Group(xs) if xs.is_empty() => vec![],
            _ => panic!("invalid opam file: invalid expression for filter {self:?}")
        }
    }
}