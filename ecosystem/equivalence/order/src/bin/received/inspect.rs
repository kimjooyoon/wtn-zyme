use super::{Kernel, Ledger, Phase, Plan, R, Value, json, policy};

pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/14"));
pub(super) const SPEC: &[u8] = include_bytes!("../../../received.inspect.json");

pub(super) struct Policy {
    plan: Plan,
    messages: [String; 9],
    prefix: String,
}

impl Policy {
    pub(super) fn load() -> R<Self> {
        let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(super::SPEC) {
            return Err((31, 2));
        }
        let plan = policy(&spec, CODE, 7, 7)?;
        let raw: [Vec<u8>; 9] =
            serde_json::from_value(spec["messages"].take()).map_err(|_| (27, 0))?;
        let mut messages = std::array::from_fn(|_| String::new());
        for (message, bytes) in messages.iter_mut().zip(raw) {
            *message = String::from_utf8(bytes).map_err(|_| (27, 0))?;
        }
        let prefix = serde_json::from_value(spec["encoding"].take()).map_err(|_| (27, 0))?;
        Ok(Self {
            plan,
            messages,
            prefix,
        })
    }

    pub(super) fn reader<'a>(&'a self, ledger: &'a Ledger, actor: &'a str) -> R<Reader<'a>> {
        Ok(Reader {
            kernel: self.plan.kernel()?,
            ledger,
            actor,
            policy: self,
        })
    }

    fn withheld(&self, ledger: &Ledger, text: &str, claim: &deals::Claim) -> Value {
        let [a, b, c, d, e, f, g, h, i] = self.messages.each_ref().map(String::as_str);
        let maker = claim.by.as_str();
        let proof = claim.proof.as_str();
        let tail = match proof.split_once('-') {
            Some(("sha256", _)) => [f, proof, g],
            Some(_) => [d, maker, e],
            None => [h, maker, i],
        };
        let mut message = [a, claim.payer.as_str(), b, maker, c].concat();
        for part in tail {
            message.push_str(part);
        }
        let mut facts = json!({
            "bytes":text.len(),"sha256":deals::hash(text.as_bytes()),
            "refusal":"not_paid","message":message
        });
        if proof.starts_with("check-") {
            facts["proof"] = proof.into();
        }
        if let Some(rules) = ledger.rules(proof) {
            facts["rules"] = rules.into();
        }
        let mut reply = error(facts.to_string());
        reply["structuredContent"] = facts;
        reply
    }
}

pub(super) struct Reader<'a> {
    kernel: Kernel<'a>,
    ledger: &'a Ledger,
    actor: &'a str,
    policy: &'a Policy,
}

fn error(message: String) -> Value {
    json!({"content":[{"text":message,"type":"text"}],"isError":true})
}

impl Reader<'_> {
    pub(super) fn project(
        &mut self,
        claim: &deals::Claim,
        data: Option<&mut Value>,
        at: usize,
    ) -> R<u64> {
        let offered = claim.phase == Phase::Offered;
        let amount = if offered {
            claim.reward.sum()
        } else {
            claim.amount
        };
        let inputs = [
            u64::from(claim.content.is_some()),
            u64::from(claim.payer.as_str() == self.actor),
            u64::from(claim.by.as_str() == self.actor),
            u64::from(offered),
            u64::from(claim.phase == Phase::Paid),
            amount,
            u64::from(claim.paid_free),
        ];
        let &[access, kind, gross, fee, net, free, earned] = self.kernel.apply(&inputs)? else {
            return Err((26, at));
        };
        if access == 1 && inputs[1] | inputs[2] != 1 {
            return Err((26, at));
        }
        if let Some(data) = data {
            match kind {
                0 => (),
                1 => {
                    data["if_paid"] = json!({"gross":gross,"fee":fee,"net":net});
                    data["proof"] =
                        json!((!claim.proof.is_empty()).then_some(claim.proof.as_str()));
                }
                2 => {
                    data["paid"] = json!({"day":claim.since,"gross":gross,"fee":fee,"net":net,
                        "free":free,"earned":earned});
                }
                _ => return Err((26, at)),
            }
        }
        Ok(access)
    }

    pub(super) fn row(&mut self, op: u8, id: &str, at: usize) -> R<Value> {
        let (claim, mut data) = if op == 2 {
            match self.ledger.inspect(id) {
                Ok(pair) => pair,
                Err(reason) => return Ok(error(reason)),
            }
        } else {
            let text = match self.ledger.content(id) {
                Ok(text) => text,
                Err(reason) => return Ok(error(reason)),
            };
            (self.ledger.find(id).ok_or((11, at))?, Value::String(text))
        };
        let access = self.project(&claim, (op == 2).then_some(&mut data), at)?;
        if op == 1 {
            let text = data.as_str().ok_or((11, at))?;
            match access {
                1 => {
                    let encoded = claim.proof.is_empty() && text.starts_with(&self.policy.prefix);
                    data = json!({"value":data});
                    if encoded {
                        data["encoding"] = self.policy.prefix.trim_end_matches(':').into();
                    }
                }
                2 if !id.contains('.') => {
                    return Ok(self.policy.withheld(self.ledger, text, &claim));
                }
                _ => return Err((26, at)),
            }
        }
        Ok(json!({"content":[],"structuredContent":data}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_and_amounts() {
        let policy = Policy::load().unwrap();
        let mut kernel = policy.plan.kernel().unwrap();
        for mask in 0u64..8 {
            let access = match mask {
                1 => 2,
                3 | 5 | 7 => 1,
                _ => 0,
            };
            for kind in 0..3 {
                for amount in [
                    0,
                    1,
                    2,
                    19,
                    20,
                    21,
                    39,
                    40,
                    41,
                    999_999_999,
                    1_000_000_000,
                    u64::MAX,
                ] {
                    let gross: u64 = if kind == 0 { 0 } else { amount };
                    let fee = gross.div_ceil(20);
                    let net = gross - fee;
                    for part in [0, net / 2, net] {
                        let inputs = [
                            mask & 1,
                            mask >> 1 & 1,
                            mask >> 2 & 1,
                            u64::from(kind == 1),
                            u64::from(kind == 2),
                            amount,
                            part,
                        ];
                        let (free, earned) = if kind == 2 {
                            (part, net - part)
                        } else {
                            (0, 0)
                        };
                        assert_eq!(
                            kernel.apply(&inputs).unwrap(),
                            [access, kind, gross, fee, net, free, earned]
                        );
                    }
                }
            }
        }
    }
}
