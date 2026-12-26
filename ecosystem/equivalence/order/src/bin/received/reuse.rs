use super::{Frame, Kernel, Ledger, Phase, R, Scope, Value, earn, matching, policy, take};
use lines::Document as _;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.reuse.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/19"));

struct Request<'a> {
    call: u64,
    source: &'a str,
    ids: Vec<&'a str>,
    floors: [u64; 2],
}

struct Decision {
    totals: [u64; 5],
    error: String,
}

impl Decision {
    fn deny(error: String) -> Self {
        Self {
            totals: [0; 5],
            error,
        }
    }

    fn packet(&self, id: u64, actor: &str, frame: &[u8]) -> R<Vec<u8>> {
        let digest = deals::hash(&[actor.as_bytes(), &[0], frame].concat());
        let [gross, fee, earned, free, remaining] = self.totals;
        let mut data = vec![0u8; 4];
        let reply = (
            19,
            id,
            digest,
            u8::from(self.error.is_empty()),
            gross,
            fee,
            earned,
            free,
            remaining,
            &self.error,
        );
        rmp_serde::encode::write(&mut data, &reply).map_err(|_| (27, 0))?;
        let size = u32::try_from(data.len() - 4).map_err(|_| (4, 0))?;
        data[..4].copy_from_slice(&size.to_le_bytes());
        Ok(data)
    }
}

impl<'a> Request<'a> {
    fn decode(mut data: &'a [u8], n: usize) -> R<Self> {
        if n > 64 {
            return Err((4, 0));
        }
        let keys = earn::dictionary(&mut data)?;
        if keys.len() > n + 1 {
            return Err((4, 0));
        }
        let call = earn::word(&mut data, 0)?;
        let mask = take(&mut data, 1)?[0];
        let floors = [earn::word(&mut data, 0)?, earn::word(&mut data, 0)?];
        if !(1..1 << 53).contains(&call)
            || mask > 3
            || floors
                .iter()
                .enumerate()
                .any(|(i, &v)| v > 64_000_000_000 || (v != 0 && mask & (1 << i) == 0))
        {
            return Err((26, 0));
        }
        let mut used = [false; 65];
        let mut name = |k: u8, i: usize| -> R<&'a str> {
            let key = *keys.get(k as usize).ok_or((26, i))?;
            used[k as usize] = true;
            Ok(key)
        };
        let source = name(take(&mut data, 1)?[0], 0)?;
        let mut ids = Vec::with_capacity(n);
        for (i, &slot) in take(&mut data, n)?.iter().enumerate() {
            ids.push(name(slot, i)?);
        }
        if !data.is_empty() {
            return Err((27, n));
        }
        if let Some(i) = used[..keys.len()].iter().position(|&flag| !flag) {
            return Err((26, i));
        }
        Ok(Self {
            call,
            source,
            ids,
            floors,
        })
    }

    fn assess(
        &self,
        ledger: &Ledger,
        actor: &str,
        error: &[String; 12],
        mut kernel: Kernel<'_>,
    ) -> R<Decision> {
        if !self.source.is_ascii() && !ledger.has(self.source) {
            return Err((26, 0));
        }
        let mut keys = BTreeSet::new();
        for (i, &id) in self.ids.iter().enumerate() {
            if !id.is_ascii() && !ledger.has(id) {
                return Err((26, i));
            }
            if !keys.insert(id) {
                return Ok(Decision::deny(error[0].clone()));
            }
        }
        let mut by_payer = BTreeMap::new();
        let mut values = [0; 9];
        for (i, id) in keys.into_iter().enumerate() {
            let Some(job) = ledger.active_claim(id) else {
                return Ok(Decision::deny(
                    error[if ledger.has(id) { 2 } else { 1 }].clone(),
                ));
            };
            if job.phase != Phase::Offered
                || job.payer == actor
                || (!job.by.is_empty() && job.by != actor)
            {
                return Ok(Decision::deny(error[2].clone()));
            }
            if job.proof.is_empty() {
                return Ok(Decision::deny([id, &error[3]].concat()));
            }
            if job.amount != job.reward.sum() || job.amount > 1_000_000_000 {
                return Err((26, i));
            }
            let previous = by_payer.entry(job.payer).or_insert(0);
            let next = kernel.apply(&[
                job.reward.free,
                job.reward.earned,
                u64::from(!job.by.is_empty()),
                *previous,
                values[1],
                values[2],
                values[3],
                values[4],
                values[5],
                self.floors[0],
                self.floors[1],
            ])?;
            values.copy_from_slice(next);
            *previous = values[0];
        }
        let [_, _, _, gross, fee, earned, free, remaining, reject] = values;
        if reject != 0 {
            let (at, value, minimum) = match reject {
                1 => (4, earned, self.floors[0]),
                2 => (6, remaining, self.floors[1]),
                _ => return Err((26, 0)),
            };
            let reason = format!("{}{value}{}{minimum}{}", error[at], error[at + 1], error[8]);
            return Ok(Decision::deny(reason));
        }
        for (i, id) in self.ids.iter().enumerate() {
            let statement = format!("reuse {id} {actor} {}", self.source);
            if let Err(reason) = ledger.check(&statement) {
                return Ok(Decision::deny(format!(
                    "{}{}{}{reason}{}",
                    error[9],
                    i + 1,
                    error[10],
                    error[11]
                )));
            }
        }
        Ok(Decision {
            totals: [gross, fee, earned, free, remaining],
            error: String::new(),
        })
    }
}

pub(super) fn run(frame: Frame<'_>, actor: &str, bytes: &[u8]) -> R<Vec<u8>> {
    let request = Request::decode(frame.data, frame.n)?;
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    let base: Value = serde_json::from_slice(matching::SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(matching::SPEC) || base["base"][1] != deals::hash(earn::SPEC)
    {
        return Err((31, 2));
    }
    earn::verify()?;
    let plan = policy(&spec, CODE, 11, 9)?;
    let raw: [Vec<u8>; 12] = serde_json::from_value(spec["errors"].take()).map_err(|_| (27, 0))?;
    let mut errors = std::array::from_fn(|_| String::new());
    for (slot, data) in errors.iter_mut().zip(raw) {
        *slot = String::from_utf8(data).map_err(|_| (27, 0))?;
    }
    Scope::open(true)?.paired(&frame.versions, |_, ledger| {
        let reply = request.assess(ledger, actor, &errors, plan.kernel()?)?;
        reply.packet(request.call, actor, bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigned_floor() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 11, 9).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for amount in [2u64, 19, 20, 21, 39, 40, 41, 999_999_999, 1_000_000_000] {
            for free in [0, 1, amount / 2, amount - 1, amount] {
                let (charge, payout) = deals::Purse {
                    free,
                    earned: amount - free,
                }
                .split_fee();
                for assigned in [0, 1] {
                    let earned = 30 + payout.earned;
                    let active = 30 + payout.earned * assigned;
                    let payer = 10 + payout.earned * assigned;
                    let largest = 20.max(payer);
                    let remaining = active - largest;
                    for min in [earned, earned + 1] {
                        for floor in [remaining, remaining + 1] {
                            let expected = if floor > remaining {
                                2
                            } else {
                                u64::from(min > earned)
                            };
                            let answer = kernel
                                .apply(&[
                                    free,
                                    amount - free,
                                    assigned,
                                    10,
                                    30,
                                    20,
                                    40,
                                    2,
                                    30,
                                    min,
                                    floor,
                                ])
                                .unwrap();
                            assert_eq!(
                                answer,
                                [
                                    payer,
                                    active,
                                    largest,
                                    40 + amount,
                                    2 + charge.sum(),
                                    earned,
                                    8 + payout.free,
                                    remaining,
                                    expected
                                ]
                            );
                        }
                    }
                }
            }
        }
    }
}
