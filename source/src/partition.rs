use crate::{LIMIT, Result, Value, json};
use std::{collections::BTreeSet, path::Path};
use syn::spanned::Spanned;

fn width(items: &[syn::Item]) -> usize {
    items
        .iter()
        .map(|it| {
            if let syn::Item::Mod(m) = it
                && let Some((_, child)) = &m.content
            {
                1 + width(child)
            } else {
                1
            }
        })
        .sum()
}

fn selected(items: &[syn::Item], a: usize, b: usize) -> Result<usize> {
    let mut count = 0;
    for item in items {
        let left = item.span().start().line;
        let right = item.span().end().line;
        if left > b || right < a {
            continue;
        }
        if let syn::Item::Mod(m) = item
            && let Some((_, children)) = &m.content
            && left < a
            && right > b
        {
            return selected(children, a, b);
        }
        if left < a || right > b || matches!(item, syn::Item::Mod(_)) {
            return Err("item".into());
        }
        count += 1;
    }
    Ok(count)
}

fn relocate(text: &mut String, file: &syn::File) -> Result<()> {
    use syn::visit::Visit;
    struct Paths(Vec<(std::ops::Range<usize>, String)>, bool);
    impl<'ast> Visit<'ast> for Paths {
        fn visit_macro(&mut self, m: &'ast syn::Macro) {
            if let Some(key) = m.path.get_ident()
                && matches!(
                    key.to_string().as_str(),
                    "include" | "include_bytes" | "include_str"
                )
            {
                if let Ok(s) = m.parse_body::<syn::LitStr>() {
                    let old = s.value();
                    if Path::new(&old).is_relative() {
                        self.0
                            .push((s.span().byte_range(), format!("{:?}", format!("../{old}"))));
                    }
                } else if !m.tokens.to_string().contains("CARGO_MANIFEST_DIR") {
                    self.1 = true;
                }
            }
            syn::visit::visit_macro(self, m)
        }
    }
    let mut paths = Paths(vec![], false);
    paths.visit_file(file);
    if paths.1 {
        return Err("dynamic".into());
    }
    for (at, target) in paths.0.into_iter().rev() {
        if text.get(at.clone()).is_none() {
            return Err("literal".into());
        }
        text.replace_range(at, &target);
    }
    Ok(())
}

pub fn partition(key: &str, id: &str, body: &str, parts: &Value) -> Result<Value> {
    if !key.ends_with(".rs")
        || !key.split('/').all(|s| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        })
    {
        return Err("path".into());
    }
    let path = Path::new(key);
    let dir = path.file_stem().ok_or("name")?.to_str().ok_or("utf8")?;
    let items = syn::parse_file(body)?.items;
    let rows: Vec<_> = body.split_inclusive('\n').collect();
    let mut out = Vec::new();
    let mut used = BTreeSet::new();
    let mut entry = String::new();
    let mut first = 0;
    let mut count = 0;
    for p in parts.as_array().ok_or("parts")? {
        let [name, start, last] = p.as_array().ok_or("part")?.as_slice() else {
            return Err("part".into());
        };
        let name = name.as_str().ok_or("name")?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b == b'_' || b.is_ascii_lowercase() || b.is_ascii_digit())
            || !used.insert(name)
        {
            return Err("name".into());
        }
        let a = start.as_u64().ok_or("from")? as usize;
        let b = last.as_u64().ok_or("to")? as usize;
        if a <= first || b < a || b > rows.len() || b - a >= LIMIT {
            return Err("range".into());
        }
        let moved = selected(&items, a, b)?;
        let mut text = rows[a - 1..b].concat();
        let fragment = syn::parse_file(&text)?;
        if moved == 0 || fragment.items.len() != moved {
            return Err("empty".into());
        }
        relocate(&mut text, &fragment)?;
        text.truncate(text.trim_end().len());
        text.push('\n');
        let target = format!("{dir}/{name}.rs");
        entry.push_str(&rows[first..a - 1].concat());
        entry.push_str(&format!("include!(\"{target}\");\n"));
        out.push(json!([path.with_file_name(&target), text]));
        first = b;
        count += moved;
    }
    entry.push_str(&rows[first..].concat());
    if count == 0 || width(&syn::parse_file(&entry)?.items) + count != width(&items) + out.len() {
        return Err("loss".into());
    }
    if entry.lines().count() > LIMIT {
        return Err("remaining".into());
    }
    out.push(json!([key, entry]));
    Ok(json!([id, count, out]))
}

pub fn emit() -> Result<()> {
    use std::io::BufRead;
    for row in std::io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&row?)?;
        let [key, pin, parts] = v.as_array().ok_or("plan")?.as_slice() else {
            return Err("plan".into());
        };
        let name = key.as_str().ok_or("key")?;
        if !name.ends_with(".rs")
            || Path::new(name)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("path".into());
        }
        for p in Path::new(name)
            .ancestors()
            .filter(|p| !p.as_os_str().is_empty())
        {
            if std::fs::symlink_metadata(p)?.is_symlink() {
                return Err("link".into());
            }
        }
        let meta = std::fs::metadata(name)?;
        if !meta.is_file() || meta.len() > 8 << 20 {
            return Err("source".into());
        }
        let bytes = std::fs::read(name)?;
        let digest = crate::hash(&bytes);
        if pin != &digest {
            return Err("stale".into());
        }
        let value = partition(name, &digest, std::str::from_utf8(&bytes)?, parts)
            .inspect_err(|_| eprintln!("{}", json!([-1, name])))?;
        println!("{value}");
    }
    Ok(())
}
