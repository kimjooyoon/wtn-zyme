use super::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) type Sources = BTreeMap<String, String>;
pub(super) type Scopes = BTreeMap<String, (usize, String)>;

fn render(graph: &Catalog, rows: &[Value], out: &Path) -> Result<String> {
    if graph.groups.len() != rows.len() {
        return Err("catalog_size".into());
    }
    let mut sources = BTreeMap::new();
    let mut scopes = BTreeMap::new();
    for ((scope, group), row) in graph.groups.iter().zip(rows) {
        let pin = row[4].as_str().ok_or("pin")?;
        let index = evidence::index(&out.join(scope), pin)?;
        if row[0] != *scope || index["scope"] != *scope {
            return Err("catalog_scope".into());
        }
        scopes.insert(scope.to_owned(), (roots(&index)?.len(), pin.to_owned()));
        let keys = graph.order(group)?;
        let closure = index["sources"].as_array().ok_or("source_set")?;
        if keys.len() != closure.len() {
            return Err("source_count".into());
        }
        for (key, rec) in keys.into_iter().zip(closure) {
            let sha = rec[1].as_str().ok_or("source")?;
            if rec[0] != key
                || sources
                    .insert(key, sha.to_owned())
                    .is_some_and(|v| v != sha)
            {
                return Err("source_mismatch".into());
            }
        }
    }
    table(graph, &sources, &scopes)
}

pub(super) fn table(graph: &Catalog, sources: &Sources, scopes: &Scopes) -> Result<String> {
    if scopes.len() != graph.groups.len()
        || sources.len() != graph.imports.len()
        || graph.imports.len() > u16::MAX as usize
    {
        return Err("catalog_size".into());
    }
    let paths: Vec<_> = graph.imports.keys().collect();
    let mut owners = BTreeMap::new();
    let mut table = format!("pub(super) const KERNEL: &str = {KERNEL:?};\n");
    table.push_str("#[rustfmt::skip]\npub(super) static GROUPS: &[Group] = &[\n");
    for (i, (scope, group)) in graph.groups.iter().enumerate() {
        let (count, pin) = scopes.get(scope).ok_or("missing_scope")?;
        writeln!(table, "    ({scope:?}, {count}, {pin:?}),")?;
        for path in group {
            if owners.insert(path, i).is_some() {
                return Err("duplicate_path".into());
            }
        }
    }
    table.push_str("];\n#[rustfmt::skip]\npub(super) static MODULES: &[Module] = &[\n");
    for (key, deps) in &graph.imports {
        let group = owners.get(key).ok_or("scope")?;
        let hash = sources.get(key).ok_or("source")?;
        let edges = deps
            .iter()
            .map(|k| paths.binary_search(&k).map_err(|_| "import"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        writeln!(table, "    ({key:?}, {group}, {hash:?}, &{edges:?}),")?;
    }
    table.push_str("];\n");
    Ok(table)
}

pub(super) fn check(graph: &Catalog, rows: &[Value], out: &Path) -> Result<String> {
    let candidate = render(graph, rows, out)?;
    let path = out.join("table.rs");
    fs::File::create_new(&path)?.write_all(candidate.as_bytes())?;
    if fs::read_to_string("src/blood/table.rs").ok().as_ref() != Some(&candidate) {
        return Err("review_table".into());
    }
    digest(&path)
}

pub(super) fn scoped(graph: &Catalog, scope: &str, row: &Value) -> Result<()> {
    let path = graph.groups[scope].first().ok_or("empty_group")?;
    let view = wtn_zyme::Agent::preview_task(&json!("blood_lean"), &json!([["show", path]]))
        .map_err(|_| "review_table")?;
    let preview = &view[0]["preview"];
    if preview["scope"] != scope || preview["index_sha256"] != row[4] {
        return Err("review_table".into());
    }
    Ok(())
}
