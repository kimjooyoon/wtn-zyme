use super::{
    Frame, Kernel, Ledger, Phase, R, Scope, Value, earn, inspect, json, policy, respond, take,
};
use std::collections::BTreeMap;

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.purchase.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/21"));

struct Order<'a> {
    ids: Vec<&'a str>,
    first: u64,
    skip: u8,
}

impl<'a> Order<'a> {
    fn parse(mut data: &'a [u8], n: usize) -> R<Self> {
        let ids = earn::dictionary(&mut data)?;
        if ids.len() != n {
            return Err((4, 0));
        }
        let first = earn::word(&mut data, 0)?;
        let skip = take(&mut data, 1)?[0];
        if !data.is_empty() {
            return Err((27, n));
        }
        if skip > 1 || !(1..1 << 53).contains(&first) {
            return Err((26, 0));
        }
        let room = (1u64 << 53) - first;
        if n as u64 + 2 > room {
            return Err((26, room as usize));
        }
        Ok(Self { ids, first, skip })
    }

    fn inspect(
        &self,
        db: &Ledger,
        actor: &str,
        version: &str,
        spec: &Value,
        reader: &inspect::Policy,
        mut kernel: Kernel<'_>,
    ) -> R<Vec<u8>> {
        let mut page = Page::default();
        let mut lookup = db.claim_views();
        let mut reads = Vec::new();
        for (i, &id) in self.ids.iter().enumerate() {
            let claim = lookup(id).ok_or((26, i))?;
            let phase = match claim.phase {
                Phase::Offered => 1,
                Phase::Cancelled => 2,
                Phase::Paid => 3,
                _ => 0,
            };
            let &[admit, read, count, gross, fee, net, free, earned] = kernel.apply(&[
                u64::from(claim.payer == actor),
                phase,
                claim.amount,
                u64::from(claim.paid_free),
                self.skip.into(),
                reads.len() as u64,
            ])?
            else {
                return Err((26, i));
            };
            if admit != 1 || claim.payer != actor {
                return Err((18, i));
            }
            if phase == 3 {
                page.paid([gross, fee, net, free, earned, claim.since]);
            } else {
                page.other(claim.phase_name().into());
            }
            if read == 1 {
                reads.push((i, id));
            }
            if count != reads.len() as u64 {
                return Err((26, i));
            }
        }
        let summary = page.result(db.day, version, spec);
        let mut out = Vec::new();
        respond(&mut out, self.first, &summary, 0)?;
        deliver(
            &mut out,
            self.first,
            &reads,
            reader.reader(db, actor)?,
            spec,
        )?;
        Ok(out)
    }
}

#[derive(Default)]
pub(super) struct Page {
    slots: Vec<Value>,
    seen: BTreeMap<[u64; 6], usize>,
    rows: Vec<[u64; 6]>,
}

impl Page {
    pub(super) fn paid(&mut self, values: [u64; 6]) -> &[u64; 6] {
        let index = *self.seen.entry(values).or_insert_with(|| {
            self.rows.push(values);
            self.rows.len() - 1
        });
        self.slots.push(Value::from(index));
        &self.rows[index]
    }

    pub(super) fn other(&mut self, phase: Value) {
        self.slots.push(phase);
    }

    pub(super) fn result(self, day: u64, version: &str, spec: &Value) -> Value {
        json!({"content":[],"structuredContent":{"columns":spec["receipt"],"day":day,
            "revision":version,"positions":self.slots,"rows":self.rows}})
    }
}

pub(super) fn deliver(
    out: &mut Vec<u8>,
    first: u64,
    reads: &[(usize, &str)],
    mut check: inspect::Reader<'_>,
    spec: &Value,
) -> R<()> {
    let meta = spec["error_meta"].as_str().ok_or((27, 0))?;
    for (j, &(i, id)) in reads.iter().enumerate() {
        let mut result = check.row(1, id, i)?;
        if result["isError"] == true {
            result["_meta"] = json!({(meta):0});
        }
        respond(out, first + 1 + j as u64, &result, j + 1)?;
    }
    let head = json!({"content":[],"structuredContent":{"unchanged":true}});
    respond(out, first + 1 + reads.len() as u64, &head, reads.len() + 1)?;
    Ok(())
}

pub(super) fn run(frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    let request = Order::parse(frame.data, frame.n)?;
    let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(earn::SPEC) {
        return Err((31, 2));
    }
    earn::verify()?;
    let reader = inspect::Policy::load()?;
    let plan = policy(&spec, CODE, 6, 8)?;
    Scope::open(true)?.paired(&frame.versions, |_, db| {
        request.inspect(
            db,
            actor,
            &frame.versions[1],
            &spec,
            &reader,
            plan.kernel()?,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_payout() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 6, 8).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for payer in [0u64, 1] {
            for phase in 0..4 {
                for skip in [0, 1] {
                    for gross in [2u64, 19, 20, 21, 40, 1_000_000_000] {
                        let fee = gross.div_ceil(20);
                        let net = gross - fee;
                        for free in [0, net / 2, net] {
                            let read =
                                u64::from(payer == 1 && (skip == 0 || !matches!(phase, 1 | 2)));
                            let mut expected = [payer, read, 17 + read, 0, 0, 0, 0, 0];
                            if phase == 3 && payer == 1 {
                                expected[3..].copy_from_slice(&[gross, fee, net, free, net - free]);
                            }
                            assert_eq!(
                                kernel
                                    .apply(&[payer, phase, gross, free, skip, 17])
                                    .unwrap(),
                                expected
                            );
                        }
                    }
                }
            }
        }
        assert!(kernel.apply(&[1, 3, 2, 2, 0, 0]).is_err());
    }
}
