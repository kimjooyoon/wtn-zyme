use super::super::edge::{self, Selection};
use super::{R, Value, policy, respond, word};
use wtn_zyme::Plan;

pub(in super::super) const SPEC: &[u8] = include_bytes!("../../../received.cost.json");
pub(in super::super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/16"));

pub(super) struct Series {
    pub(super) first: u64,
    pub(super) start: u64,
    step: u64,
    count: usize,
    plan: Plan,
    selector: Option<u8>,
}

impl Series {
    pub(super) fn decode(mut data: &[u8], count: usize, version: u8) -> R<Self> {
        let first = word(&mut data, 0)?;
        let start = word(&mut data, 0)?;
        let step = word(&mut data, 0)?;
        let selector = match version {
            16 => None,
            17 => Some(edge::selector(&mut data, count)?),
            _ => return Err((27, 0)),
        };
        if !data.is_empty() {
            return Err((27, count));
        }
        if !(1..1 << 53).contains(&first) || start > 256_000_000_000 || (count == 1) != (step == 0)
        {
            return Err((26, 0));
        }
        let until = (1u64 << 53) - first;
        let costs = 1 + (256_000_000_000 - start).checked_div(step).unwrap_or(0);
        if until.min(costs) < count as u64 {
            return Err((26, until.min(costs) as usize));
        }
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(super::SPEC) {
            return Err((31, 2));
        }
        let plan = policy(&spec, CODE, 5, 4)?;
        Ok(Self {
            first,
            start,
            step,
            count,
            plan,
            selector,
        })
    }

    pub(super) fn project(self, mut result: Value) -> R<Vec<u8>> {
        let earned = result["structuredContent"]["earned"]
            .as_u64()
            .ok_or((26, 0))?;
        let range = match self.selector {
            None => 0..self.count,
            Some(mode) => {
                match edge::select(mode, self.first, self.count, earned, self.start, self.step)? {
                    Selection::Counts(bytes) => return Ok(bytes),
                    Selection::Rows(range) => range,
                }
            }
        };
        let mut kernel = self.plan.kernel()?;
        let mut reply = Vec::with_capacity(range.len() * 256);
        for i in range {
            let &[id, cost, negative, diff] =
                kernel.apply(&[earned, self.start, self.step, i as u64, self.first])?
            else {
                return Err((26, i));
            };
            let delta = i64::try_from(diff).map_err(|_| (26, i))?;
            let margin = if negative == 1 { -delta } else { delta };
            result["structuredContent"]["cost"] = cost.into();
            result["structuredContent"]["margin"] = margin.into();
            respond(&mut reply, id, &result, i)?;
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn series(n: usize, first: u64, cost: u64, step: u64) -> R<Series> {
        let bytes = [first, cost, step].map(u64::to_le_bytes).concat();
        Series::decode(&bytes, n, 16)
    }

    #[test]
    fn edges() {
        let max = 256_000_000_000;
        let end = 1 << 53;
        let high = series(128, end - 128, max - 127, 1).unwrap();
        let rows = high
            .project(json!({"content":[],"structuredContent":{"earned":max-1}}))
            .unwrap();
        let mut seen = 0;
        for (i, line) in std::str::from_utf8(&rows).unwrap().lines().enumerate() {
            let row: Value = serde_json::from_str(line).unwrap();
            assert_eq!(row["id"], end - 128 + i as u64);
            assert_eq!(
                row["result"]["structuredContent"]["cost"],
                max - 127 + i as u64
            );
            assert_eq!(row["result"]["structuredContent"]["margin"], 126 - i as i64);
            seen += 1;
        }
        assert_eq!(seen, 128);
        series(1, end - 1, max, 0).unwrap();
        for (n, id, cost, step, at) in [
            (1, 0, 0, 0, 0),
            (1, end, 0, 0, 0),
            (1, 1, max + 1, 0, 0),
            (1, 1, 0, 1, 0),
            (2, 1, 0, 0, 0),
            (2, 1, 1, u64::MAX, 1),
            (2, end - 1, 0, 1, 1),
            (128, end - 127, 0, 1, 127),
            (128, 1, max - 126, 1, 127),
            (128, end - 2, max - 4, 1, 2),
        ] {
            assert_eq!(series(n, id, cost, step).err(), Some((26, at)));
        }
    }
}
