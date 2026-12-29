use super::{Case, Path, Result, Value, check, envelope, family, hash, json, program};
use wtn_zyme::preview::Rows;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/group/projection.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/preview_rows.smt2",
    include_bytes!("../../../../../../proof/ledger/preview_rows.smt2"),
);
const DESIGN: &str = "63428cc18df0b79d73b89ab508ce86514dcdb2235ed5c1b76002eb486e735b6b";
const CAP: usize = 4096;

fn measure(cases: &[Case]) -> Result<Value> {
    let name = family(&cases[0].spec).ok_or("projection_family")?;
    let answer: Vec<_> = cases
        .iter()
        .flat_map(|c| c.answer.iter().copied())
        .collect();
    let pages = answer.iter().filter(|&&x| x == 10).count();
    let n: usize = cases.iter().map(|c| c.input[0].len()).sum();
    let joined = (pages <= 16 && n <= 1 << 20 && answer.len() + 11 <= 262145)
        .then(|| envelope(&answer))
        .transpose()?;
    let rows = Rows::index(&answer).ok_or("projection_index")?;
    let mut indexes = vec![rows];
    if let Some(b) = joined.as_ref() {
        indexes.push(Rows::index(b).ok_or("projection_joined")?);
    }
    let mut scratch = vec![];
    let mut lengths = vec![];
    let mut refused = 0usize;
    let mut digest = sha2::Sha256::default();
    use sha2::Digest;
    let mut lines = answer[..answer.len() - 1].split(|&x| x == 10);
    for p in 0..pages {
        let (op, unique, data): (u8, usize, Vec<Value>) =
            serde_json::from_slice(lines.next().ok_or("projection_page")?)?;
        check(op == 71, "projection_op")?;
        for (i, row) in data.iter().enumerate() {
            let mut ideal =
                serde_json::to_vec(&(76, p, i, data.len(), unique, i + 1, [row], false))?;
            ideal.push(10);
            digest.update(&ideal);
            let fits = ideal.len() <= CAP;
            if fits {
                lengths.push(ideal.len());
            } else {
                refused += 1;
            }
            for ix in &indexes {
                let r = ix.select([p, i, 1, CAP], &mut scratch);
                if fits {
                    check(
                        r.is_ok() && scratch == ideal[..ideal.len() - 1],
                        "projection_row",
                    )?;
                } else {
                    check(r == Err((27, 5)) && scratch.is_empty(), "projection_large")?;
                }
            }
        }
    }
    check(
        lines.next().is_none() && !lengths.is_empty(),
        "projection_end",
    )?;
    lengths.sort_unstable();
    let n = lengths.len();
    let bytes = [
        lengths[0],
        lengths[(n - 1) / 2],
        lengths[(95 * n).div_ceil(100) - 1],
        lengths[n - 1],
        lengths.iter().sum::<usize>(),
    ];
    Ok(json!([
        name,
        pages,
        hash(&answer),
        indexes.len(),
        n,
        refused,
        bytes,
        hex::encode(digest.finalize())
    ]))
}

pub(in crate::native::duel::columns) fn collect(cases: &[Case]) -> Result<Value> {
    check(cases.len() == 90, "projection_cases")?;
    let data = cases
        .as_chunks::<10>()
        .0
        .iter()
        .map(|group| measure(group))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!([hash(PROOF.1), data]))
}

pub(in crate::native) fn probe(bin: &Path) -> Result<Value> {
    let evidence = collect(&program::build(bin)?.cases)?;
    Ok(json!([hash(&serde_json::to_vec(&evidence[1])?), evidence]))
}

pub(super) fn pages(data: &Value, groups: &[Value]) -> Result<Vec<Value>> {
    let [proof, records] = data.as_array().ok_or("projection_raw")?.as_slice() else {
        return Err("projection_record".into());
    };
    let entries = records.as_array().ok_or("projection_entries")?;
    check(
        *proof == hash(PROOF.1)
            && entries.len() == groups.len()
            && hash(&serde_json::to_vec(records)?) == DESIGN,
        "projection_design",
    )?;
    let mut out = vec![Value::Null];
    let mut totals = [0u64; 3];
    for (r, group) in entries.iter().zip(groups) {
        let s = &group[0];
        check(
            r[0] == s[0]
                && r[1] == s[1][0]
                && r[2] == s[2][2]
                && r[3] == 1 + u64::from(!s[3].is_null()),
            "projection_binding",
        )?;
        let id = format!("preview_group/{}", hash(&serde_json::to_vec(s)?));
        for (total, value) in totals.iter_mut().zip([&r[4], &r[5], &r[6][4]]) {
            *total += value.as_u64().ok_or("projection_measure")?;
        }
        out.push(json!([
            "preview_rows",
            r[0],
            r[1],
            [s[1][3], s[3][1]],
            r[4],
            r[5],
            r[6],
            r[7],
            id
        ]));
    }
    out[0] = json!(["preview_rows","summary",{"raw":"/ledger/raw/columns/13","unit":"one_row_JSON_LF",
        "fields":["pages","full_B_split_joined","served","refused","min_p50_p95_max_sum_B","oracle_sha256","group"],
        "served_refused_sum_B":totals,"cap_B":CAP,"probe":[13,88,4],"op":76,"input_included":false,
        "compile_included":false,"WTN_timed":false,"authority":[],"promote":false,"dispatch":false}]);
    Ok(out)
}

pub(in crate::native::duel) fn link(g: &mut crate::Graph, node: &str) {
    if !g.data.files.contains(FILE) {
        return;
    }
    let Some(rows) = g.ledger.as_ref().and_then(Value::as_array) else {
        return;
    };
    for r in rows.iter().filter(|r| r[0] == "preview_rows") {
        if let (Some(group), Some(stamp)) = (r[8].as_str(), r[7].as_str()) {
            let id = format!("preview_rows/{stamp}");
            g.data.nodes.insert(id.clone());
            g.data.link("wtn-zyme#preview_rows", "observed_on", &id);
            g.data.link(&id, "uses", group);
            g.data.link(&id, "observed_on", node);
            g.data.link(&id, "measured_by", FILE);
            g.data
                .link(&id, "checked_by", "wtn-zyme/proof/ledger/preview_rows.smt2");
        }
    }
}
