use crate::{BTreeMap, Data, Result};
use syn::{Expr, ItemConst, Lit, spanned::Spanned};

type Location = (String, String, usize, usize);

#[derive(Default)]
pub struct Tools {
    exports: Vec<(String, String)>,
    declared: BTreeMap<(String, String), Vec<Location>>,
    faults: Vec<String>,
}

impl Tools {
    fn declare(&mut self, repo: &str, name: &str, file: &str, expr: &Expr) -> bool {
        if let Expr::Call(call) = expr
            && let Expr::Path(f) = call.func.as_ref()
            && f.path.is_ident("Tool")
            && call.args.len() == 4
            && let Some(Expr::Lit(first)) = call.args.first()
            && let Lit::Str(text) = &first.lit
            && !text.value().is_empty()
            && text
                .value()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        {
            let id = format!("{repo}#{}", text.value());
            self.declared
                .entry((repo.into(), name.into()))
                .or_default()
                .push((
                    id,
                    file.to_owned(),
                    call.span().start().line,
                    call.span().end().line,
                ));
            return true;
        }
        false
    }

    pub fn read(&mut self, file: &str, item: &ItemConst) {
        let Some((repo, path)) = file.split_once('/') else {
            return;
        };
        if path != "src/mcp.rs" && !path.starts_with("src/mcp/") {
            return;
        }
        if item.ident != "TOOLS" {
            self.declare(repo, &item.ident.to_string(), file, &item.expr);
            return;
        }
        let Expr::Reference(r) = &*item.expr else {
            self.faults.push(file.into());
            return;
        };
        let Expr::Array(a) = &*r.expr else {
            self.faults.push(file.into());
            return;
        };
        for (i, expr) in a.elems.iter().enumerate() {
            let name = if let Expr::Path(p) = expr {
                p.path.segments.last().unwrap().ident.to_string()
            } else {
                let name = format!("{file}:{i}");
                if !self.declare(repo, &name, file, expr) {
                    self.faults.push(file.into());
                    continue;
                }
                name
            };
            self.exports.push((repo.to_owned(), name));
        }
    }

    pub fn index(self, data: &mut Data) -> Result<()> {
        for file in self.faults {
            data.fault(&file, "registry", "TOOLS");
        }
        for (repo, name) in self.exports {
            let Some([row]) = self
                .declared
                .get(&(repo.clone(), name.clone()))
                .map(Vec::as_slice)
            else {
                data.fault(&repo, "registry", &name);
                continue;
            };
            let (id, path, start, end) = row;
            data.nodes.insert(id.clone());
            data.link(id, "mcp", path);
            data.defs
                .entry(id.clone())
                .or_default()
                .insert((path.clone(), *start, *end));
        }
        Ok(())
    }
}

#[test]
fn registry_only_counts_exported_tools_once() {
    let mut g = crate::tests::workspace();
    let text = r#"
    const EXTRA: Tool = Tool("extra","",&[],false);
    const PRIVATE: Tool = Tool("schema_only","",&[],false);
    const TOOLS: &[Tool]=&[a::EXTRA, Tool("app","",&[],false), Tool("extra","",&[],true)];
    "#;
    let file = "wtn/src/mcp.rs".to_owned();
    g.files.insert(
        file,
        crate::git::File {
            id: crate::hash(text.as_bytes()),
            text: text.into(),
            bytes: text.len(),
            lines: text.lines().count(),
        },
    );
    g.connect().unwrap();
    assert!(g.data.faults.is_empty());
    assert_eq!(g.inventory.live.len(), 3);
    assert_eq!(g.inventory.live["wtn#extra"], "mcp");
    assert!(!g.inventory.live.contains_key("wtn#schema_only"));
}
