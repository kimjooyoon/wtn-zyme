use crate::{Data, hash};
use std::path::{Component, Path, PathBuf};
use syn::{
    Expr, ItemMod, Lit, Meta,
    spanned::Spanned,
    visit::{self, Visit},
};

fn resolve(base: &Path, file: &str) -> Option<String> {
    let mut path = base.to_owned();
    for c in Path::new(file).components() {
        match c {
            Component::Normal(s) => path.push(s),
            Component::CurDir => (),
            Component::ParentDir if path.components().count() > 1 => {
                path.pop();
            }
            _ => return None,
        }
    }
    path.to_str().map(str::to_owned)
}

struct Scan<'a> {
    file: &'a str,
    body: &'a str,
    dirs: Vec<PathBuf>,
    data: &'a mut Data,
}

impl Scan<'_> {
    fn symbol(&mut self, id: &syn::Ident, span: proc_macro2::Span, block: &syn::Block) {
        let a = span.start().line;
        let b = span.end().line;
        let row = (self.file.to_string(), a, b);
        self.data
            .defs
            .entry(id.to_string())
            .or_default()
            .insert(row.clone());
        if b >= a + 7 {
            let mut normalized = String::new();
            if let Some(raw) = self.body.get(block.span().byte_range()) {
                for line in raw.lines() {
                    normalized.push_str(line.trim());
                    normalized.push('\n');
                }
                if normalized.len() >= 256 {
                    self.data
                        .dupes
                        .entry(hash(normalized.as_bytes()))
                        .or_default()
                        .insert(row);
                }
            }
        }
    }
}

impl<'ast> Visit<'ast> for Scan<'_> {
    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        crate::plan::origin(self.data, self.file, item);
        visit::visit_item_static(self, item);
    }
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.data.registry.read(self.file, item);
        visit::visit_item_const(self, item);
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.symbol(&item.sig.ident, item.span(), &item.block);
        visit::visit_item_fn(self, item);
    }
    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.symbol(&item.sig.ident, item.span(), &item.block);
        visit::visit_impl_item_fn(self, item);
    }
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        let name = item.ident.to_string();
        let dir = self.dirs.last().unwrap();
        if let Some((_, items)) = &item.content {
            self.dirs.push(dir.join(name));
            for src in items {
                self.visit_item(src);
            }
            self.dirs.pop();
        } else {
            for attr in &item.attrs {
                if attr.path().is_ident("path")
                    && let Meta::NameValue(p) = &attr.meta
                    && let Expr::Lit(v) = &p.value
                    && let Lit::Str(s) = &v.lit
                {
                    let base = if self.dirs.len() == 1 {
                        Path::new(self.file).parent().unwrap()
                    } else {
                        dir
                    };
                    if let Some(to) = resolve(base, &s.value()) {
                        self.data.link(self.file, "path", &to);
                    }
                    return;
                }
            }
            let candidates = [format!("{name}.rs"), format!("{name}/mod.rs")];
            let mut paths = vec![dir.clone()];
            if self.dirs.len() == 1 {
                let sibling = Path::new(self.file).parent().unwrap().to_owned();
                if dir != &sibling {
                    paths.push(sibling);
                }
            }
            for path in paths {
                for file in &candidates {
                    if let Some(to) = resolve(&path, file)
                        && self.data.files.contains(&to)
                    {
                        self.data.link(self.file, "mod", &to);
                        return;
                    }
                }
            }
            self.data
                .unresolved
                .insert((self.file.to_owned(), "mod".into(), name));
        }
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        if let Some(ident) = m.path.get_ident() {
            let kind = ident.to_string();
            if matches!(kind.as_str(), "include" | "include_str" | "include_bytes")
                && let Ok(s) = m.parse_body::<syn::LitStr>()
                && let Some(to) = resolve(Path::new(self.file).parent().unwrap(), &s.value())
            {
                self.data.link(self.file, &kind, &to);
            }
        }
        visit::visit_macro(self, m);
    }
}

pub fn scan(data: &mut Data, file: &str, body: &str) {
    let path = Path::new(file);
    let mut dir = path.parent().unwrap().to_owned();
    let stem = path.file_stem().unwrap().to_str().unwrap();
    if !matches!(stem, "lib" | "main" | "mod") {
        dir.push(stem);
    }
    let mut visitor = Scan {
        data,
        file,
        body,
        dirs: vec![dir],
    };
    match syn::parse_file(body) {
        Ok(ast) => visitor.visit_file(&ast),
        Err(e) => {
            visitor.data.unresolved.insert((
                file.to_owned(),
                "parse".into(),
                e.span().start().line.to_string(),
            ));
        }
    }
}
