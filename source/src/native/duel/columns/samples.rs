use super::{PAIRS, Result, Row, Value, check, delta, json};
use std::collections::BTreeMap;

struct Series {
    data: Box<[u8]>,
    ptr: String,
    scope: &'static str,
}

#[derive(Default)]
pub(crate) struct Index(BTreeMap<&'static str, BTreeMap<String, Series>>);

impl Index {
    fn insert(
        &mut self,
        key: &'static str,
        id: &str,
        ptr: String,
        rows: &[Row],
        scope: &'static str,
    ) -> Result<()> {
        let data = serde_json::to_vec(&delta::encode(rows)?)?.into_boxed_slice();
        let entry = Series { data, ptr, scope };
        check(
            self.0
                .entry(key)
                .or_default()
                .insert(id.into(), entry)
                .is_none(),
            "sample_duplicate",
        )
    }

    pub(crate) fn build(raw: &Value) -> Result<Self> {
        let mut table = Self::default();
        let v = &raw["columns"];
        for (key, group, scope) in [
            ("columns", "/2", "cold_process"),
            ("resident", "/4/2", "resident_block"),
        ] {
            let Some(list) = v.pointer(group) else {
                continue;
            };
            for (i, entry) in list.as_array().ok_or("sample_entries")?.iter().enumerate() {
                if key == "columns" && entry[1].as_array().is_some_and(|r| r.len() == 1) {
                    continue;
                }
                let id = if key == "columns" {
                    &entry[0][0]
                } else {
                    let index = usize::try_from(entry[0].as_u64().ok_or("sample_index")?)?;
                    &v[4][1][index][0]
                };
                table.insert(
                    key,
                    id.as_str().ok_or("sample_id")?,
                    format!("/ledger/raw/columns{group}/{i}/1"),
                    &super::points(entry)?,
                    scope,
                )?;
            }
        }
        let p = &raw["phase"];
        for (i, part) in ["train", "holdout"].into_iter().enumerate() {
            if let Some(c) = p.get(3) {
                let rows = super::super::phase::events::aggregate(&c[2][i][2])?;
                table.insert(
                    "event_commit",
                    part,
                    format!("/ledger/raw/phase/3/2/{i}/2"),
                    &rows,
                    "add_snapshot_sum_ns_max_peak",
                )?;
            }
            if let Some(c) = p.get(4) {
                let rows: Vec<Row> = serde_json::from_value(c[3][i].clone())?;
                table.insert(
                    "phase_layout",
                    part,
                    format!("/ledger/raw/phase/4/3/{i}"),
                    &rows,
                    "snapshot_cold_process",
                )?;
            }
        }
        Ok(table)
    }

    fn get(&self, table: &str, id: &str) -> Option<&Series> {
        self.0.get(table)?.get(id)
    }

    pub(crate) fn next(&self, table: &str, id: &str) -> Option<Value> {
        self.get(table, id)?;
        Some(json!(["work", ["pairs", table, id]]))
    }

    pub(crate) fn query(&self, args: &[Value], ledger: Option<&Value>) -> Option<Vec<Value>> {
        let [table, id, tail @ ..] = args else {
            return None;
        };
        let series = self.get(table.as_str()?, id.as_str()?)?;
        let source = ledger?.as_array()?.first()?;
        if source[0] != "source" {
            return None;
        }
        let one = match tail {
            [] => None,
            [i] => Some(usize::try_from(i.as_u64()?).ok().filter(|x| *x < PAIRS)?),
            _ => return None,
        };
        let rows = delta::decode(&serde_json::from_slice(&series.data).ok()?).ok()?;
        let mut out = vec![
            json!(["source", source[1], source[2], source[3]]),
            json!(["pairs", table, id, series.scope, series.ptr, PAIRS]),
            json!([
                "index",
                "candidate_first",
                "baseline_ns",
                "baseline_peak_B",
                "candidate_ns",
                "candidate_peak_B"
            ]),
        ];
        for (i, row) in rows.iter().enumerate() {
            if one.is_none_or(|j| j == i) {
                out.push(json!(row));
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_bind_to_their_own_record_even_when_orders_differ() {
        let left: Vec<_> = (0..31u64)
            .map(|i| [i, i % 2, 201 + i, 4096, 311 + i, 8192])
            .collect();
        let mut right = left.clone();
        right[30][5] = 8191;
        let cold = delta::encode(&left).unwrap();
        let resident = delta::encode(&right).unwrap();
        let raw = json!({"columns":[0,0,[[["x"],cold],[["held"],[[0,0,1,2,3,4]]]],0,
            [null,[["z"],["x"]],[[1,resident],[0,left]]]]});
        let index = Index::build(&raw).unwrap();
        let head = json!([["source", ["hash", 17, 1], "arm64_linux", "ledger"]]);
        let ask = |v: Value| index.query(v.as_array().unwrap(), Some(&head));
        let full = ask(json!(["columns", "x"])).unwrap();
        assert_eq!(full.len(), 34);
        assert_eq!(full[33], json!(left[30]));
        let one = ask(json!(["resident", "x", 30])).unwrap();
        assert_eq!(one[3], json!(right[30]));
        assert_eq!(one[1][4], "/ledger/raw/columns/4/2/0/1");
        assert_eq!(one[0], head[0]);
        assert!(
            index
                .query(json!(["columns", "x"]).as_array().unwrap(), None)
                .is_none()
        );
        for k in [
            json!(["columns", "held"]),
            json!(["columns", "z"]),
            json!(["columns", "x", -1]),
            json!(["columns", "x", 31]),
            json!(["columns", "x", "1"]),
            json!(["resident", "x", 0, 1]),
        ] {
            assert!(ask(k).is_none());
        }
        let mut dup = raw;
        dup["columns"][4][1][0][0] = json!("x");
        assert!(Index::build(&dup).is_err());
    }
}
