use super::super::{SUBJECTS, VARIANTS};
use super::{Path, Result, Row, Task, Value, check, json, triad};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/scatter/short.rs";
const BASE: u8 = 73;

pub(crate) fn collect(wt: &Path, zy: &Path) -> Result<(Vec<Vec<Row>>, Value)> {
    let mut rows = Vec::with_capacity(SUBJECTS.len() * VARIANTS.len());
    let mut extra = Vec::with_capacity(SUBJECTS.len());
    for subject in SUBJECTS {
        let task = Task::new(subject)?;
        for mode in VARIANTS {
            if mode == BASE {
                let (paired, arm) = triad(&task, wt, zy, mode)?;
                rows.push(paired);
                extra.push(arm);
            } else {
                rows.push(task.pair(wt, zy, mode)?);
            }
        }
    }
    check(extra.len() == SUBJECTS.len(), "short_mode")?;
    Ok((rows, Value::Array(extra)))
}

pub(super) struct Probe<'a> {
    pub subject: (usize, u16),
    pub mode: Value,
    pub sample: &'a Value,
    pub extra: &'a Value,
    pub base_path: String,
    pub path: String,
}

pub(super) fn probes(raw: &Value) -> Result<Vec<Probe<'_>>> {
    let Some(v) = raw["scatter"].get(2) else {
        return Ok(Vec::new());
    };
    let small = v
        .as_array()
        .filter(|s| s.len() == SUBJECTS.len())
        .ok_or("short_count")?;
    let idx = VARIANTS
        .iter()
        .position(|m| *m == BASE)
        .ok_or("short_mode")?;
    let mut out = Vec::with_capacity(SUBJECTS.len());
    for (j, (&subject, extra)) in SUBJECTS.iter().zip(small).enumerate() {
        let r = j * VARIANTS.len() + idx;
        let sample = raw["samples"].get(r).ok_or("short_samples")?;
        out.push(Probe {
            subject,
            mode: json!(BASE),
            sample,
            extra,
            base_path: format!("/ledger/raw/samples/{r}"),
            path: format!("/ledger/raw/scatter/2/{j}/2"),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{PAIRS, Prepared, controls, replay};
    use super::*;

    fn tiny() -> Result<Value> {
        let mut samples = Vec::new();
        let mut extra = Vec::new();
        for (j, subject) in SUBJECTS.into_iter().enumerate() {
            let t = Task::new(subject)?;
            let p = Prepared::new(&t)?;
            for m in VARIANTS {
                let timing = if m == BASE { 10000 + j } else { 1 };
                samples.push(
                    (0..PAIRS)
                        .map(|i| [i, i % 2, timing, 30000, 5000, 20000])
                        .collect::<Vec<_>>(),
                );
            }
            let more = (0..PAIRS)
                .map(|i| [i, i % 4, 2200, 15000])
                .collect::<Vec<_>>();
            extra.push(json!([p.id, p.ns, more]));
        }
        Ok(
            json!({"samples":samples,"scale":[null,null,[null,null]],"scatter":[controls(None)?,[],extra]}),
        )
    }

    #[test]
    fn snapshot_hold_still_reports_two_distinct_paired_reads_without_qualifying() -> Result<()> {
        let ledger = json!({"ledger":{"raw":tiny()?}});
        let pages = replay(&ledger["ledger"]["raw"], &json!([]))?;
        let pairs: Vec<_> = pages.iter().filter(|r| r[1] == "pair").collect();
        let refs: Vec<_> = pages.iter().filter(|r| r[1] == "raw").collect();
        assert_eq!([pairs.len(), refs.len()], [2, 2]);
        for (i, p) in pairs.iter().enumerate() {
            assert_eq!(p[2], SUBJECTS[i].0 * 6);
            assert_eq!(p[8], BASE);
            assert_eq!(p[9][0][0], 10000 + i);
            for k in [2, 3] {
                let rows = ledger.pointer(refs[i][k].as_str().unwrap()).unwrap();
                assert_eq!(rows.as_array().unwrap().len(), PAIRS);
                assert_eq!(rows[0][2], if k == 2 { 10000 + i } else { 2200 });
            }
        }
        let route = &pages.last().unwrap()[2];
        assert_eq!(route["decision"], "screen");
        assert!(route["selected"].is_null());
        assert_eq!(route["dispatch"], false);
        Ok(())
    }

    #[test]
    fn extra_arm_cannot_borrow_a_different_input_or_hide_order_and_peak() -> Result<()> {
        let raw = tiny()?;
        for (path, value) in [
            ("/scatter/2", json!([])),
            ("/scatter/2/0", raw["scatter"][2][1].clone()),
            ("/scatter/2/0/2/0/1", json!(1)),
            ("/scatter/2/1/2/1/3", json!(0)),
            ("/samples/3/30/1", json!(1)),
            ("/samples/7/1/3", json!(0)),
        ] {
            let mut bad = raw.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(replay(&bad, &json!([])).is_err(), "{path}");
        }
        Ok(())
    }
}
