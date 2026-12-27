use super::catalog;
use crate::Data;
use syn::{Expr, Lit, spanned::Spanned};

fn values(node: &Expr) -> Option<&syn::ExprArray> {
    let Expr::Reference(r) = node else {
        return None;
    };
    let Expr::Array(a) = r.expr.as_ref() else {
        return None;
    };
    Some(a)
}

fn string(expr: &Expr) -> Option<String> {
    let Expr::Lit(x) = expr else { return None };
    let Lit::Str(s) = &x.lit else { return None };
    Some(s.value())
}

fn extract(data: &mut Data, file: &str, node: &Expr) -> Option<()> {
    let c = catalog();
    for g in &values(node)?.elems {
        let Expr::Tuple(pair) = g else { return None };
        if pair.elems.len() != 2 {
            return None;
        }
        let family = string(&pair.elems[0])?;
        for r in &values(&pair.elems[1])?.elems {
            let Expr::Tuple(row) = r else { return None };
            let fields = row.elems.iter().map(string).collect::<Option<Vec<_>>>()?;
            let [key, input, output, probe, reject, metric, prior] = fields.as_slice() else {
                return None;
            };
            let id = format!("{family}.{key}");
            let leaf = c.items.get(&id)?;
            let after = (!prior.is_empty()).then(|| format!("{family}.{prior}"));
            if input != leaf.input
                || output != leaf.output
                || probe != leaf.probe
                || reject != leaf.reject
                || metric != leaf.check.0
                || after != leaf.after
                || data.defs.contains_key(&id)
            {
                return None;
            }
            let span = row.span();
            data.defs.entry(id.clone()).or_default().insert((
                file.into(),
                span.start().line,
                span.end().line,
            ));
            data.link(&id, "designed_at", file);
        }
    }
    Some(())
}

pub fn origin(data: &mut Data, file: &str, item: &syn::ItemStatic) {
    if file.starts_with("wtn-zyme/source/src/plan/")
        && file.ends_with("_map.rs")
        && item.ident == "ROWS"
        && extract(data, file, &item.expr).is_none()
    {
        data.fault(file, "mismatched_design", "ROWS");
    }
}

#[test]
fn edited_design_does_not_borrow_a_compiled_definition() {
    let file = "wtn-zyme/source/src/plan/product_map.rs";
    let text = include_str!("product_map.rs");
    let id = "wtn-zyme#feature_index.symbol_origin";
    let mut data = Data::default();
    crate::syntax::scan(&mut data, file, text);
    assert!(data.faults.is_empty());
    let (source, a, b) = data.defs[id].first().unwrap();
    assert_eq!(source, file);
    assert_eq!(a, b);
    assert!(text.lines().nth(a - 1).unwrap().contains("symbol_origin"));
    assert!(!data.edges.contains(&(id.into(), "src".into(), file.into())));
    let mut bad = Data::default();
    crate::syntax::scan(
        &mut bad,
        file,
        &text.replacen("token_origin_map", "wrong_result", 1),
    );
    assert!(!bad.faults.is_empty());
    assert!(!bad.defs.contains_key(id));
}
