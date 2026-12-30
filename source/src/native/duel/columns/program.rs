use super::{Result, Value, check, hash, json, octets};
use crate::plan::{catalog, fixtures};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use wtn_zyme::Agent;

pub(super) struct Case {
    pub spec: Value,
    pub input: [Vec<u8>; 2],
    pub answer: Vec<u8>,
    pub prepared: super::resident::Prepared,
    mismatches: usize,
}

struct Source {
    id: &'static str,
    op: &'static str,
    rows: Vec<(Value, Value)>,
    wtn: usize,
    refused: usize,
}

#[derive(Default)]
struct Page {
    input: Vec<Value>,
    expected: Vec<Value>,
    bytes: [usize; 2],
}

impl Page {
    fn flush(&mut self, case: &mut Case) -> Result<()> {
        let rows = Value::Array(std::mem::take(&mut self.input));
        let frame = Agent::column_frame(&rows).map_err(|_| "column_pack")?;
        let distinct: BTreeSet<_> = rows
            .as_array()
            .ok_or("column_batch")?
            .iter()
            .map(serde_json::to_vec)
            .collect::<std::result::Result<_, _>>()?;
        let want = serde_json::to_vec(&(71, distinct.len(), &self.expected))?;
        let reference = serde_json::to_vec(&(71, &rows))?;
        let candidate = serde_json::to_vec(&frame)?;
        case.mismatches += [
            Agent::stream_bundle(&reference),
            Agent::stream_columns(&candidate),
        ]
        .iter()
        .filter(|out| out.as_deref() != Some(want.as_slice()))
        .count();
        check(case.mismatches == 0, "column_reference")?;
        case.prepared.push(&rows, &reference, &candidate, &want)?;
        for (buf, data) in case.input.iter_mut().zip([reference, candidate]) {
            buf.extend(data);
            buf.push(10);
        }
        case.answer.extend(want);
        case.answer.push(10);
        self.expected.clear();
        self.bytes = [0; 2];
        Ok(())
    }
}

impl Source {
    fn compile(self) -> Result<Case> {
        let mut case = Case {
            spec: Value::Null,
            input: Default::default(),
            answer: Vec::new(),
            prepared: Default::default(),
            mismatches: 0,
        };
        let mut page = Page::default();
        let n = self.rows.len();
        let samples = &self.rows[..n - self.wtn];
        let observed = match self.op {
            "fx_slice" => json!(
                self.rows
                    .iter()
                    .map(|(_, v)| serde_json::to_vec(&v[0]).map(|b| b.len() + 1))
                    .collect::<std::result::Result<Vec<_>, _>>()?
                    .into_iter()
                    .max()
                    .ok_or("lookup_extent")?
            ),
            "resume_need" => json!(
                self.rows
                    .iter()
                    .map(|(_, want)| serde_json::to_vec(&want[0]).map(|b| b.len()))
                    .collect::<std::result::Result<Vec<_>, _>>()?
                    .into_iter()
                    .max()
                    .ok_or("restart_bytes")?
            ),
            "body_mode" => json!(
                samples
                    .iter()
                    .filter_map(|(r, _)| r[1][0][0].as_str())
                    .collect::<BTreeSet<_>>()
                    .len()
            ),
            "body_assemble" => json!(
                samples
                    .iter()
                    .filter_map(|(_, y)| y[0]["preview"][2][0].as_array().map(Vec::len))
                    .max()
                    .ok_or("column_assembly")?
            ),
            "body_denials" | "body_claims" => {
                let mut leaks = 0;
                for (_, y) in &self.rows {
                    let bytes = serde_json::to_string(y)?;
                    leaks += [
                        "marker42",
                        "ff6d61726b65723432",
                        r#""ff""#,
                        r#""6666""#,
                        "[255]",
                        "[102,102]",
                    ]
                    .iter()
                    .filter(|k| bytes.contains(**k))
                    .count();
                }
                json!(leaks)
            }
            _ if self.op.starts_with("body_") => json!(samples.len()),
            _ => Value::Null,
        };
        let code = Agent::column_frame(&json!([self.rows.first().ok_or("column_empty")?.0]))
            .map_err(|_| "column_code")?[2]
            .take();
        for (row, expected) in self.rows {
            let a = serde_json::to_vec(&row)?.len() + 1;
            let b = serde_json::to_vec(&expected)?.len() + 1;
            if page.input.len() == 512
                || page.bytes[0] + a + 16 > 1 << 18
                || page.bytes[1] + b + 16 > 1 << 18
            {
                check(!page.input.is_empty(), "column_extent")?;
                page.flush(&mut case)?;
            }
            page.bytes[0] += a;
            page.bytes[1] += b;
            page.input.push(row);
            page.expected.push(expected)
        }
        page.flush(&mut case)?;
        let observed = if self.wtn > 0 && self.op != "fx_prefix" && observed.is_null() {
            json!(case.mismatches)
        } else {
            observed
        };
        let [a, b] = &case.input;
        let y = &case.answer;
        let pages = y.iter().filter(|b| **b == 10).count();
        check(
            a.len().max(b.len()).max(y.len()) <= 8 << 20 && pages <= 512,
            "column_group",
        )?;
        case.spec = json!([
            self.id,
            self.op,
            code,
            [n - self.wtn, self.wtn, self.refused],
            pages,
            [a.len(), b.len(), y.len()],
            [hash(a), hash(b), hash(y)],
            observed
        ]);
        Ok(case)
    }
}

pub(super) struct Batch {
    pub original: Value,
    pub cases: Vec<Case>,
    pub extension: Value,
    pub positions: Value,
    pub restart: Value,
    pub discovery: Value,
}
pub(super) fn build(bin: &Path) -> Result<Batch> {
    prepare(bin, None)
}

pub(super) fn input(bin: &Path, id: &str) -> Result<Vec<u8>> {
    let mut b = prepare(bin, Some(id))?;
    let mut c = b.cases.pop().ok_or("opt_case")?;
    check(c.spec[0] == id && b.cases.is_empty(), "opt_target")?;
    Ok(std::mem::take(&mut c.input[0]))
}

fn prepare(bin: &Path, only: Option<&str>) -> Result<Batch> {
    let mut sets = BTreeMap::new();
    let mut grouped = BTreeMap::new();
    for (id, op, args, want) in fixtures::column_cases() {
        let s = sets.entry(id).or_insert_with(|| Source {
            id,
            op,
            rows: Vec::new(),
            wtn: 0,
            refused: 0,
        });
        check(
            s.op == op && grouped.insert(op, id).is_none_or(|prev| prev == id),
            "column_identity",
        )?;
        if only.is_none_or(|x| x == id) {
            s.rows.push((json!([op, args]), want));
        }
    }
    let (original, _, mut jobs) = octets::verified(bin)?;
    check(original["zyme_calls"] == jobs.len(), "column_wtn_total")?;
    let extension = super::access::append(&mut jobs)?;
    let positions = super::bindings::append(&mut jobs)?;
    let restart = super::restart::append(&mut jobs)?;
    let discovery = super::lookup::append(&mut jobs)?;
    for j in jobs {
        let op = j["op"].as_str().ok_or("column_wtn_op")?;
        let id = *grouped.get(op).ok_or("column_wtn_id")?;
        let s = sets.get_mut(id).ok_or("column_wtn")?;
        let row = json!([op, j["args"]]);
        if j["want"].is_null() && j["valid"] != true {
            let rows = json!([row]);
            let f = Agent::column_frame(&rows).map_err(|_| "column_negative_layout")?;
            let alt = Agent::indexed_frame(&rows).map_err(|_| "indexed_negative_layout")?;
            check(
                Agent::stream_columns(&serde_json::to_vec(&alt)?).is_none(),
                "indexed_negative",
            )?;
            check(
                Agent::stream_columns(&serde_json::to_vec(&f)?).is_none()
                    && Agent::stream_bundle(&serde_json::to_vec(&(71, &rows))?).is_none(),
                "column_negative",
            )?;
            s.refused += 1;
        } else {
            if only.is_none_or(|x| x == id) {
                s.rows.push((
                    row,
                    json!([{"authority":"none","dispatch":false,"preview":j["want"]}]),
                ));
            }
            s.wtn += 1;
        }
    }
    check(sets.len() == 90, "column_set")?;
    let mut cases = Vec::new();
    for key in &catalog().order {
        if let Some(s) = sets.remove(key.as_str()) {
            check(
                (s.wtn > 0) == super::ids(true, true, true, true).any(|k| k == s.id),
                "column_wtn_scope",
            )?;
            let id = s.id;
            if only.is_none_or(|x| x == id) {
                cases.push(s.compile().map_err(|e| format!("{id}/{e}"))?);
            }
        }
    }
    check(
        sets.is_empty() && cases.len() == if only.is_some() { 1 } else { 90 },
        "column_set",
    )?;
    Ok(Batch {
        original,
        cases,
        extension,
        positions,
        restart,
        discovery,
    })
}
