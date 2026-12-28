use super::{DESIGN, PAIRS, Result, Row, Value, check, choice, delta, hash, json};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/group/window.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/preview_window.smt2",
    include_bytes!("../../../../../../proof/ledger/preview_window.smt2"),
);

pub(super) struct Report<'a> {
    raw: &'a [Value],
    pages: Vec<Value>,
    measured: usize,
    smaller: usize,
    eligible: usize,
}

pub(in super::super) fn paired(source: &Value, joined: &Value) -> Result<Vec<Row>> {
    let points = source
        .as_array()
        .filter(|a| a.len() == PAIRS)
        .ok_or("window_count")?;
    let mut rows = delta::decode(joined)?;
    for (row, old) in rows.iter_mut().zip(points) {
        let [ns, peak]: [u64; 2] = serde_json::from_value(old.clone())?;
        check(ns != 0 && peak != 0, "window_zero")?;
        row[2] = ns;
        row[3] = peak;
    }
    Ok(rows)
}

impl<'a> Report<'a> {
    pub(super) fn open(v: &'a Value) -> Result<Option<Self>> {
        let Some(w) = v.get(12) else { return Ok(None) };
        let [model, digest, series] = w.as_array().ok_or("window_series")?.as_slice() else {
            return Err("window_shape".into());
        };
        let raw = series.as_array().ok_or("window_records")?;
        check(
            *model == hash(PROOF.1) && digest == DESIGN && *digest == v[11][1] && raw.len() == 9,
            "window_design",
        )?;
        Ok(Some(Self {
            raw,
            pages: vec![Value::Null],
            measured: 0,
            smaller: 0,
            eligible: 0,
        }))
    }

    pub(super) fn observe(
        &mut self,
        i: usize,
        s: &Value,
        heap: &Value,
        delta: &Value,
    ) -> Result<bool> {
        let name = &s[0];
        let data = self.raw.get(i).ok_or("window_entry")?;
        if s[3].is_null() {
            check(data.is_null(), "window_unmeasured")?;
            self.pages.push(json!(["preview_window", name, "capacity"]));
            return Ok(false);
        }
        let [key, prior, points] = data.as_array().ok_or("window_entry")?.as_slice() else {
            return Err("window_row".into());
        };
        check(key == name, "window_binding")?;
        let [old, held]: [u64; 2] = serde_json::from_value(prior.clone())?;
        let [peak, retained]: [u64; 2] = serde_json::from_value(heap[1].clone())?;
        check(
            held == retained && held > 0 && old >= held && old <= 1 << 30,
            "window_heap",
        )?;
        let comparison = paired(points, delta)?;
        let mut m = choice::assess(&comparison).ok_or("window_metrics")?;
        let reasons = m["reasons"].as_array_mut().ok_or("window_reasons")?;
        if peak > old {
            reasons.push(json!("heap_peak"));
        }
        let ok = reasons.is_empty();
        self.measured += 1;
        self.smaller += usize::from(peak < old);
        self.eligible += usize::from(ok);
        let subject = format!("preview_group/{}", hash(&serde_json::to_vec(s)?));
        self.pages.push(json!([
            "preview_window",
            name,
            "binding",
            subject,
            s[3],
            s[4],
            prior,
            heap[1]
        ]));
        self.pages.push(json!([
            "preview_window",
            name,
            "resident_block",
            m["baseline"],
            m["candidate"],
            m["ratio_milli"]
        ]));
        self.pages.push(json!([
            "preview_window",
            name,
            "guard",
            ok,
            m["reasons"],
            ["work", ["pairs", "preview_window", name, 0]]
        ]));
        Ok(ok)
    }

    pub(super) fn finish(mut self) -> Vec<Value> {
        self.pages[0] = json!(["preview_window","summary",{"arms":["retained","window"],"op":118,
            "shared_candidate":"preview_group","pairs":self.measured*PAIRS,
            "families":self.measured,"heap_lower":self.smaller,"eligible":self.eligible,
            "WTN_timed":false,"heap":["peak_B","held_B"],"block":["ns","RSS_B"],
            "fields":["min","p50","p95","p99","max","spread_bp"],"limit_bp":choice::LIMIT_BP,
            "dispatch":false,"promote":false,"next":["work",["preview_window","family"]]}]);
        self.pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_measurements_remain_ordered_bound_and_complete() -> Result<()> {
        let rows = (0..PAIRS as u64)
            .map(|i| [i, i % 2, 70, 8192, 19, 4096])
            .collect::<Vec<_>>();
        let joined = delta::encode(&rows)?;
        let points = json!(vec![[50, 8192]; PAIRS]);
        let pair = paired(&points, &joined)?;
        assert!(
            pair.iter()
                .zip(&rows)
                .all(|(p, r)| p[0..2] == r[0..2] && p[2] == 50 && p[4..] == r[4..])
        );
        assert!(paired(&json!(vec![[50, 8192]; PAIRS - 1]), &joined).is_err());
        let mut bad = points.clone();
        bad[7][1] = json!(0);
        assert!(paired(&bad, &joined).is_err());
        let mut v = json!(vec![Value::Null; 13]);
        v[11] = json!([null, DESIGN]);
        let s = json!(["a", [], [], [128, 128, "code", "reply"], 4]);
        let heap = json!([[400, 140], [250, 140]]);
        let e = json!(["a", [350, 140], points]);
        v[12] = json!([hash(PROOF.1), DESIGN, vec![e; 9]]);
        assert!(Report::open(&v)?.unwrap().observe(0, &s, &heap, &joined)?);
        v[12][2][0][1][0] = json!(240);
        assert!(!Report::open(&v)?.unwrap().observe(0, &s, &heap, &joined)?);
        for (index, bad) in [(0, json!("wrong")), (1, json!([410, 142])), (2, json!([]))] {
            let mut w = v.clone();
            w[12][2][0][index] = bad;
            assert!(
                Report::open(&w)?
                    .unwrap()
                    .observe(0, &s, &heap, &joined)
                    .is_err()
            );
        }
        v[12][0] = json!("unverified");
        assert!(Report::open(&v).is_err());
        Ok(())
    }
}
