use super::{
    Frame, Kernel, Ledger, Phase, R, Scope, Value, earn, json, length, policy, respond, take,
};

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.match.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/18"));

struct Search<'a> {
    source: &'a str,
    first: u64,
    minimum: u64,
    limit: usize,
    ids: bool,
    cursor: &'a str,
}

impl<'a> Search<'a> {
    fn decode(mut data: &'a [u8], pages: usize) -> R<Self> {
        let keys = earn::dictionary(&mut data)?;
        let &[source] = keys.as_slice() else {
            return Err((4, 0));
        };
        let first = earn::word(&mut data, 0)?;
        let minimum =
            u32::from_le_bytes(take(&mut data, 4)?.try_into().map_err(|_| (27, 0))?) as u64;
        let limit = usize::from(take(&mut data, 1)?[0]);
        let mode = take(&mut data, 1)?[0];
        let n = length(&mut data)?;
        let cursor = str::from_utf8(take(&mut data, n)?).map_err(|_| (26, 0))?;
        if !data.is_empty() {
            return Err((27, pages));
        }
        if !(1..1 << 53).contains(&first)
            || minimum > 1_000_000_000
            || !(1..=64).contains(&limit)
            || mode > 1
        {
            return Err((26, 0));
        }
        let room = (1u64 << 53) - first;
        if pages as u64 > room {
            return Err((26, room as usize));
        }
        if !cursor.is_empty() {
            let (price, name) = cursor.split_once(' ').ok_or((26, 0))?;
            if price.len() != 10 || !price.bytes().all(|b| b.is_ascii_digit()) || name.is_empty() {
                return Err((26, 0));
            }
            lines::events::name(name, 500).map_err(|_| (26, 0))?;
        }
        Ok(Self {
            source,
            first,
            minimum,
            limit,
            ids: mode == 1,
            cursor,
        })
    }

    fn error(&self, spec: &Value, index: usize) -> R<Vec<u8>> {
        let message: Vec<u8> =
            serde_json::from_value(spec["errors"][index].clone()).map_err(|_| (27, 0))?;
        let text = String::from_utf8(message).map_err(|_| (27, 0))?;
        let mut out = Vec::new();
        respond(
            &mut out,
            self.first,
            &json!({"isError":true,"content":[{"type":"text","text":text}]}),
            0,
        )?;
        Ok(out)
    }

    fn query(
        &self,
        ledger: &Ledger,
        actor: &str,
        frame: &Frame<'_>,
        spec: &Value,
        mut kernel: Kernel<'_>,
    ) -> R<Vec<u8>> {
        let Some(prior) = ledger.claim_views()(self.source) else {
            return if self.source.is_ascii() {
                self.error(spec, 0)
            } else {
                Err((26, 0))
            };
        };
        let mut inputs = [
            u64::from(prior.phase == Phase::Paid),
            u64::from(prior.by == actor),
            u64::from(!prior.proof.is_empty()),
            u64::from(prior.content.is_some()),
            0,
            0,
            0,
            0,
            self.minimum,
        ];
        if kernel.apply(&inputs)?[0] != 1 {
            return self.error(spec, 1);
        }
        let mut stream = ledger.proof_views(actor, self.cursor).peekable();
        if !self.cursor.is_empty()
            && stream
                .peek()
                .is_none_or(|(key, _, _)| key.as_str() != self.cursor)
        {
            return Err((26, 0));
        }
        let mut out = Vec::new();
        for page in 0..frame.n {
            let mut list = Vec::with_capacity(self.limit);
            let (mut gross, mut fee, mut earned) = (0u64, 0u64, 0u64);
            let mut scanned = 0;
            for (_, id, job) in stream.by_ref().take(256) {
                scanned += 1;
                inputs[4] = u64::from(job.payer != actor);
                inputs[5] = u64::from(job.proof == prior.proof);
                inputs[6] = job.reward.free;
                inputs[7] = job.reward.earned;
                let &[_, hit, value, charge, net, credit] = kernel.apply(&inputs)? else {
                    return Err((26, page));
                };
                if hit == 0 {
                    continue;
                }
                if value != job.amount || value > 1_000_000_000 {
                    return Err((26, page));
                }
                gross += value;
                fee += charge;
                earned += credit;
                list.push(if self.ids {Value::String(id.to_string())}else{
                    json!({"id":id.as_str(),"payer":job.payer,"assigned":!job.by.is_empty(),"gross":value,"fee":charge,"net":net,"earned":credit})
                });
                if list.len() == self.limit {
                    break;
                }
            }
            let next = stream.peek().map(|(pos, _, _)| pos.as_str());
            let mut result = json!({"content":[],"structuredContent":{
                "who":actor,"source":self.source,"revision":frame.versions[1],"day":ledger.day,
                "scanned":scanned,"skipped_programs":0,"next_cursor":next,
                "gross":gross,"fee":fee,"net":gross-fee,"earned":earned
            }});
            result["structuredContent"][if self.ids { "ids" } else { "items" }] =
                Value::Array(list);
            respond(&mut out, self.first + page as u64, &result, page)?;
            if next.is_none() {
                break;
            }
        }
        Ok(out)
    }
}

pub(super) fn run(frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    let request = Search::decode(frame.data, frame.n)?;
    let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(earn::SPEC) {
        return Err((31, 2));
    }
    earn::verify()?;
    let plan = policy(&spec, CODE, 9, 6)?;
    Scope::open(true)?.paired(&frame.versions, |_, ledger| {
        request.query(ledger, actor, &frame, &spec, plan.kernel()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payout_and_authority() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 9, 6).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for mask in 0..64u64 {
            let mut input = [0u64; 9];
            for (i, value) in input.iter_mut().take(6).enumerate() {
                *value = mask >> i & 1;
            }
            for gross in [2, 3, 19, 20, 21, 39, 40, 41, 999_999_999, 1_000_000_000] {
                for free in [0, 1, gross / 2, gross - 1, gross] {
                    let purse = deals::Purse {
                        free,
                        earned: gross - free,
                    };
                    let (charge, net) = purse.split_fee();
                    for floor in [0, net.earned, net.earned + 1, 1_000_000_000] {
                        input[6..].copy_from_slice(&[free, gross - free, floor]);
                        let source = u64::from(mask & 15 == 15);
                        let matched = u64::from(mask == 63 && net.earned >= floor);
                        assert_eq!(
                            kernel.apply(&input).unwrap(),
                            [source, matched, gross, charge.sum(), net.sum(), net.earned]
                        );
                    }
                }
            }
        }
        assert!(kernel.apply(&[1, 1, 1, 1, 0, 1, u64::MAX, 1, 1]).is_err());
    }
}
