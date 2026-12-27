use super::{Data, Result, Value, json, number, page, push, reject};

pub(super) fn append(jobs: &mut Vec<Value>, data: &Data) -> Result<()> {
    let mut defs = vec![];
    let mut keys = vec![];
    let mut recipes = vec![];
    let mut live = vec![];
    let mut aliases = vec![];
    let mut prefixes = std::collections::BTreeSet::from([
        String::new(),
        data.raw["miss"].as_str().ok_or("lookup_miss")?.to_owned(),
    ]);
    for (offset, s) in data.symbols.iter().enumerate() {
        let key = offset + 1;
        let name = s[0].as_str().ok_or("lookup_name")?;
        for i in 1..=name.len() {
            prefixes.insert(name[..i].to_owned());
        }
        keys.push((name, key));
        defs.push(json!([key, s[1], data.pin, s[2], s[3], null]));
        let arity = number(&s[4])?;
        recipes.push(json!([key, vec![1; arity], [[s[1], false]]]));
        live.push([key, arity, 0]);
        aliases.push((name, key));
        if s[1] == 1 {
            aliases.push(("mcp::claims", key));
        }
    }
    keys.sort_unstable();
    for (i, s) in data.symbols.iter().enumerate() {
        let key = i + 1;
        for line in number(&s[2])?..number(&s[3])? {
            push(
                jobs,
                "fx_origin",
                json!([defs, [[key, line]]]),
                json!([[[key, s[1], data.pin, line]]]),
            );
        }
        reject(jobs, "fx_origin", json!([defs, [[key, s[3]]]]));
        let arity = number(&s[4])?;
        let query = if s[1] == 1 {
            json!("mcp::claims")
        } else {
            s[0].clone()
        };
        push(
            jobs,
            "fx_alias",
            json!([live, aliases, [query, arity, 0]]),
            json!({"live":(1..=live.len()).collect::<Vec<_>>(),"matches":[[key,arity,0]]}),
        );
    }
    for n in 0..=4 {
        for module in 0..=4 {
            let hits: Vec<_> = data
                .symbols
                .iter()
                .enumerate()
                .filter(|(_, s)| s[4] == n && (module == 0 || s[1] == module))
                .map(|(i, _)| i + 1)
                .collect();
            push(
                jobs,
                "fx_shape",
                json!([recipes, vec![0; n], [[0, module]]]),
                json!(hits),
            );
        }
    }
    reject(jobs, "fx_shape", json!([recipes, vec![1; 33], []]));
    reject(
        jobs,
        "fx_alias",
        json!([
            live,
            [["mcp::delivery", 7], ["mcp::delivery", 8]],
            ["mcp::delivery", 1, 0]
        ]),
    );
    for p in &prefixes {
        let start = keys.iter().filter(|(s, _)| *s < p.as_str()).count();
        let hits: Vec<_> = keys.iter().filter(|(s, _)| s.starts_with(p)).collect();
        push(
            jobs,
            "fx_prefix",
            json!([keys, [p]]),
            json!([[start, start + hits.len()]]),
        );
        if p.ends_with("::") || p.is_empty() {
            page(
                jobs,
                "fx_cursor",
                json!([keys, data.pin, p]),
                json!(["features", data.pin, p, keys]),
                json!(hits),
                2,
            )?;
        }
    }
    keys.reverse();
    reject(jobs, "fx_prefix", json!([keys, [""]]));
    for i in 0..data.paths.len() {
        let file = i + 1;
        let mut nodes = vec![json!([file, data.pin, 0])];
        let mut edges = vec![];
        let mut trace = std::collections::BTreeMap::new();
        let mut modules = vec![json!([file, file, data.pin, data.paths[i]])];
        let mut pins = vec![[file, data.pin]];
        let mut links = vec![];
        let mut bits = 0;
        let ids = data.hit(1 << i)?;
        for &id in &ids {
            let t = &data.nodes[id - 100];
            let bit = number(&t[2])?;
            nodes.push(json!([id, id, bit]));
            edges.push((file, "call", id));
            bits |= bit;
            trace.entry(bit).or_insert([file, id]);
            modules.push(json!([id, id, data.pin, t[0]]));
            pins.push([id, data.pin]);
            links.push([id, file]);
        }
        let graph = json!([nodes, edges]);
        push(
            jobs,
            "fx_effect",
            json!([graph, file]),
            json!([bits, trace.into_iter().collect::<Vec<_>>()]),
        );
        reject(jobs, "fx_effect", json!([graph, 99]));
        for allow in 0..8 {
            let forbidden = bits & !allow;
            push(
                jobs,
                "fx_absence",
                json!([graph, [90], [91], allow, file]),
                json!([
                    if forbidden == 0 {
                        "available"
                    } else {
                        "denied"
                    },
                    forbidden
                ]),
            );
        }
        for (key, reason) in [(90, "removed"), (91, "unsupported"), (92, "unknown")] {
            push(
                jobs,
                "fx_absence",
                json!([graph, [90], [91], 7, key]),
                json!([reason, 0]),
            );
        }
        reject(jobs, "fx_absence", json!([graph, [file], [], 7, file]));
        for j in 0..=edges.len() {
            let shown = &edges[j..];
            let want = json!({"edges":shown,"more":false});
            let reserve = 4096
                - serde_json::to_vec(&json!({"authority":"none","dispatch":false,"preview":want}))?
                    .len();
            push(
                jobs,
                "fx_slice",
                json!([graph, file, &edges[..j], 4096, reserve]),
                want,
            );
        }
        reject(jobs, "fx_slice", json!([graph, file, [], 4096, 4096]));
        for (offset, &id) in ids.iter().enumerate() {
            pins[offset + 1][1] += 1;
            let others: Vec<_> = ids.iter().filter(|k| **k != id).collect();
            push(
                jobs,
                "fx_owner",
                json!([modules, pins, links, [data.paths[i], data.pin]]),
                json!([file, others]),
            );
            pins[offset + 1][1] -= 1;
        }
        push(
            jobs,
            "fx_owner",
            json!([modules, pins, links, [data.paths[i], data.pin]]),
            json!([file, ids]),
        );
        reject(
            jobs,
            "fx_owner",
            json!([modules, pins, [[file, file]], [data.paths[i], data.pin]]),
        );
    }
    let versions: Vec<_> = data
        .affected
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let h = super::digest(s)?;
            Ok([i + 1, usize::from_str_radix(&h[..12], 16)?])
        })
        .collect::<Result<_>>()?;
    let n = versions.len();
    for &[epoch, h] in &versions {
        let readers = [[1, epoch, h], [2, n, versions[n - 1][1]]];
        let drain: Vec<_> = (1..n).filter(|i| *i != epoch).collect();
        let retain: Vec<_> = (1..=n).filter(|i| *i == epoch || *i == n).collect();
        push(
            jobs,
            "fx_epoch",
            json!([versions, n, readers, [2]]),
            json!({"retain":retain,"drain":drain}),
        );
        reject(
            jobs,
            "fx_epoch",
            json!([versions, n, [[1, epoch, h + 1]], []]),
        );
    }
    Ok(())
}
