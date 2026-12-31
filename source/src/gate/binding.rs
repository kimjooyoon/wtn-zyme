use super::{BTreeSet, Result, V, array, check, first, hash, json, number, set, text};

pub(super) struct Bound {
    pub graph: V,
    pub plan: V,
    pub binding: V,
}

pub(super) fn bind(source: &[u8], plan: &[u8], run: u64, attempt: u64) -> Result<Bound> {
    let g = crate::record::record(source)?;
    let p = crate::record::record(plan)?;
    check(
        attempt > 0
            && g["v"] == 1
            && g["ok"] == true
            && g["hold"] == json!([])
            && p["v"] == 1
            && p["graph"] == hash(source),
    )?;
    let repo = g["repo"].as_object().ok_or("repo")?;
    check(!repo.is_empty() && repo.len() == p["repo"].as_object().ok_or("pins")?.len())?;
    for (k, row) in repo {
        let rev = text(&row[0])?;
        check(
            p["repo"][k] == rev
                && matches!(rev.len(), 40 | 64)
                && rev.bytes().all(|b| b.is_ascii_hexdigit()),
        )?;
    }
    let current = set(&p["current"])?;
    let planned = set(&p["targets"])?;
    check(!current.is_empty() && !planned.is_empty())?;
    let mut union = BTreeSet::new();
    for s in array(&p["stages"])? {
        let ids = set(&s["features"])?;
        check(ids.contains(text(&s["feature"])?))?;
        union.extend(ids);
    }
    check(union == set(&p["families"])?)?;
    let counts = &p["counts"];
    check(
        counts["current"] == current.len()
            && counts["targets"] == planned.len()
            && counts["planned"] == planned.difference(&current).count()
            && counts["in_progress"] == planned.intersection(&current).count()
            && counts["done"] == 0
            && counts["total"] == current.union(&planned).count()
            && counts["remaining"] == planned.len(),
    )?;
    let observed = p["observed"].as_object().ok_or("observed")?;
    check(observed.len() == first().len() && observed.get("repos") == Some(&json!(repo.len())))?;
    for (name, _, _) in first() {
        let _ = number(observed.get(name).ok_or("sample")?)?;
    }
    let out = json!({"v":1,"policy":hash(&serde_json::to_vec(&p["stages"])?),"graph":p["graph"],"plan":hash(plan),"repo":p["repo"],"run":run,"attempt":attempt});
    Ok(Bound {
        graph: g,
        plan: p,
        binding: out,
    })
}

impl Bound {
    pub(super) fn pack(&self, raw: &[u8]) -> Result<Vec<u8>> {
        let binding = &self.binding;
        let mut v = crate::record::record(raw)?;
        check(
            matches!(array(&v)?.len(), 3 | 4)
                && v[0]
                    == json!([
                        binding["graph"],
                        binding["run"],
                        binding["attempt"],
                        crate::plan::catalog().anchor
                    ]),
        )?;
        let mut e = json!({"binding":binding,"rows":v[1].take()});
        if let Some(receipt) = v.get_mut(3) {
            e["ledger"] = receipt.take();
        }
        if !array(&v[2])?.is_empty() {
            e["batches"] = v[2].take();
        }
        let mut bytes = serde_json::to_vec(&e)?;
        check(bytes.len() < 8 << 20)?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}
