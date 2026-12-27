use super::{Data, Result, Value, check, delta, json, number, p95, proof};
use crate::Graph;

pub(in crate::native::duel::columns) fn pages(out: &mut Vec<Value>, s: &Value) -> Result<()> {
    let reference = &s[0]["reference"];
    let data = Data::parse(reference)?;
    let q = p95(s)?;
    let mut rows = vec![];
    for r in out
        .iter()
        .filter(|r| r[0] == "columns" && (r[6] == "formal_find" || r[6] == "formal_affected"))
    {
        rows.push(json!([
            "lookup",
            r[1],
            r[6],
            r[2][2],
            r[2][3],
            if r[2][1] == "fx_prefix" {
                json!(q)
            } else {
                r[2][7].clone()
            },
            r[5],
            r[4]
        ]));
    }
    check(rows.len() == 20, "lookup_coverage")?;
    out[0][2]["lookup"] = json!(["work", "lookup"]);
    out[0][2]["formal_timed"] = json!(false);
    out.push(json!(["lookup","summary",{"subjects":rows.len(),"rows":s[0]["rows"],"refused":s[0]["denied"],
        "scope":reference["scope"],"pins":reference["pins"],"queries":reference["queries"],"combinations":data.affected.len(),
        "source":"/ledger/raw/columns/9","authority":[],"dispatch":false,"promote":false,"skip_checks":false,
        "next":[["work",["lookup","find","mcp::"]],["work",["lookup","affected",[data.paths[0]]]],["work",["lookup","id"]]]}]));
    out.push(json!(["lookup", "summary", "paths", data.paths]));
    out.push(json!([
        "lookup",
        "summary",
        "symbols",
        data.symbols.iter().map(|row| &row[0]).collect::<Vec<_>>()
    ]));
    out.push(json!(["lookup","summary","warm_prefix",{"samples":s[1].as_array().ok_or("lookup_clock")?.len(),"query_p95_us":q,
        "method":"prepared_fx_prefix_106_decode_eval_encode","formal_timed":false,"WTN_timed":false,"unit":"ns","source":"/ledger/raw/columns/9/1"}]));
    out.push(json!([
        "lookup",
        "summary",
        "proof",
        s[0]["refinement"],
        s[0]["proof"],
        s[0]["inputs"]
    ]));
    out.push(json!(["lookup", "table", reference]));
    out.extend(rows);
    Ok(())
}

fn find(data: &Data, prefix: &str) -> Option<Vec<Value>> {
    if prefix.len() > 128 || !prefix.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let mut keys: Vec<_> = data
        .symbols
        .iter()
        .enumerate()
        .map(|(i, v)| Some((v[0].as_str()?, i + 1)))
        .collect::<Option<_>>()?;
    keys.sort_unstable();
    let result = proof::execute("fx_prefix", &json!([keys, [prefix]])).ok()?;
    let [start, end]: [usize; 2] = serde_json::from_value(result[0].clone()).ok()?;
    let mut out = vec![json!([
        "find",
        "pinned_subset",
        data.raw["pins"],
        end.checked_sub(start)?,
        "exact_or_prefix",
        "formal#find"
    ])];
    if start == end {
        return Some(vec![json!([
            "hold",
            "outside_sample",
            "formal#find",
            data.raw["pins"]
        ])]);
    }
    for (name, id) in keys.get(start..end)? {
        let s = &data.symbols[*id - 1];
        let path = data.paths.get(number(&s[1]).ok()?.checked_sub(1)?)?;
        out.push(json!([
            name,
            path,
            [s[2], s[3]],
            "end_exclusive",
            "arity",
            s[4],
            ["work", ["lookup", "affected", [path]]]
        ]));
    }
    Some(out)
}

fn affected(data: &Data, changes: &[Value]) -> Option<Vec<Value>> {
    if changes.len() > data.paths.len() {
        return None;
    }
    let mut mask = 0usize;
    for path in changes {
        let Some(index) = data.paths.iter().position(|p| path == p) else {
            return Some(vec![json!([
                "hold",
                "outside_sample",
                "formal#checks",
                data.raw["pins"]
            ])]);
        };
        if mask & (1 << index) != 0 {
            return None;
        }
        mask |= 1 << index;
    }
    let roots: Vec<_> = (100..100 + data.nodes.len()).collect();
    let result = proof::execute(
        "fd_cut",
        &json!([
            delta::graph(data, 0).ok()?,
            delta::graph(data, mask).ok()?,
            roots
        ]),
    )
    .ok()?;
    if result["roots"] != data.affected[mask] {
        return None;
    }
    let mut out = vec![
        json!(["affected","file_candidates",data.raw["pins"],"formal#affected",{"skip_checks":false,"dispatch":false,"authority":[]}]),
    ];
    for id in data.hit(mask).ok()? {
        let t = data.nodes.get(id.checked_sub(100)?)?;
        let bits = number(&t[1]).ok()? & mask;
        let paths: Vec<_> = data
            .paths
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (bits & (1 << i) != 0).then_some(p))
            .collect();
        let node = t[0].as_str()?.replace('/', "#");
        out.push(json!([node, paths, ["links", node]]));
    }
    Some(out)
}

pub(crate) fn query(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    if args == [json!("index")] {
        let select = |r: &&Value| {
            r[0] == "scale"
                && (r[1] == "index"
                    || (r[1] == "build"
                        && (r[2] == "formal.index"
                            || r[2] == "formal.build"
                            || r[2] == "formal.reuse")))
        };
        let rows: Vec<_> = g
            .ledger
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(select)
            .cloned()
            .collect();
        return Some(if matches!(rows.len(), 3 | 4) {
            let mut info = vec![json!([
                "wire",
                55,
                6,
                [
                    "formal_sha",
                    "wtn_sha",
                    "lookup_digest",
                    "tool_digest",
                    "platform"
                ],
                ["key", "used_s", "now_s", "expected", "actual"],
                ["accept", "scope", "absent", "clock", "expired", "digest"]
            ])];
            info.extend(rows);
            info
        } else {
            vec![json!(["hold", "unmeasured", "formal.index"])]
        });
    }
    let [op, arg] = args else { return None };
    let op = op.as_str()?;
    if !matches!(op, "find" | "affected") {
        return None;
    }
    let table = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|r| r[0] == "lookup" && r[1] == "table"));
    let Some(row) = table else {
        return Some(vec![json!(["hold", "unmeasured", "lookup", op])]);
    };
    let data = Data::parse(&row[2]).ok()?;
    for (i, repo) in ["formal", "wtn"].iter().enumerate() {
        if g.repos.get(*repo)?.as_str() != data.raw["pins"][i].as_str()? {
            return None;
        }
    }
    match op {
        "find" => find(&data, arg.as_str()?),
        "affected" => affected(&data, arg.as_array()?),
        _ => None,
    }
}
