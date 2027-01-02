use crate::{
    Discovery, R, Value,
    award::{DECISIONS, index, read},
    json,
    readback::{self, Op, Reply, Session},
    tranche::Step,
};

pub(crate) const STEPS: &[Step] = &[Step {
    id: 2500,
    key: "reward.credit_history",
    name: "credit_history",
    fields: &[
        "[funder,unit,cap,per_operator,reserve]",
        "0..64 [need,event,author,gross]",
        "discovery_order row",
        "1..256 receipt_log ops",
    ],
    tags: "credit_history wtn-credit discovery history synthetic original award frozen gross fee net prior duplicate correction dispute review",
    out: "synthetic first,repeat,amounts,view,fix. No credit or authority",
    after: None,
}];

pub struct History {
    first: u8,
    recorded: Option<[u64; 3]>,
    steps: Vec<Reply>,
}

pub fn history(budget: [u64; 5], prior: &[[u64; 4]], finding: [u64; 7], ops: &[Op]) -> R<History> {
    if !(1..=readback::LIMIT).contains(&ops.len()) {
        return Err((4, ops.len()));
    }
    let (codes, amounts) = Discovery::order(prior, budget, &[finding, finding])?;
    let first = codes[0];
    if first != 3 {
        return Ok(History {
            first,
            recorded: None,
            steps: vec![],
        });
    }
    let [gross, fee, net] = amounts;
    if codes[1] != 1 || gross != budget[1] || net == 0 || fee.checked_add(net) != Some(gross) {
        return Err((31, 0));
    }
    let mut session = Session::default();
    Ok(History {
        first,
        recorded: Some(amounts),
        steps: session.batch(ops)?,
    })
}

impl History {
    pub fn amounts(&self) -> Option<[u64; 3]> {
        self.recorded
    }

    pub fn steps(&self) -> &[Reply] {
        &self.steps
    }

    pub fn view(&self, end: usize) -> Option<Value> {
        self.recorded?;
        let high = if end == 0 {
            1
        } else {
            self.steps.get(end - 1)?.revision
        };
        let status = match high {
            1 => "same",
            n if n % 2 == 0 => "pending",
            _ => "superseded",
        };
        Some(json!([1, high, status]))
    }

    pub fn fix(&self, end: usize) -> Option<Value> {
        let r = self.steps.get(end.checked_sub(1)?)?;
        let state = match r.code {
            b'n' => "none",
            b'o' => "open",
            b'r' => "resolved",
            _ => return None,
        };
        Some(json!([r.fix?, r.revision, r.links, state]))
    }

    pub fn preview(&self) -> Value {
        let end = self.steps.len();
        json!({"first":DECISIONS[self.first as usize],"repeat":self.recorded.map(|_|DECISIONS[1]),
            "gross_fee_net":self.recorded,"view":self.view(end),"fix":self.fix(end),
            "synthetic":true,"balance_delta":0,"native_credit":null,"holder_control":null,
            "current":null,"retry":false})
    }
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    let ("credit_history", [budget, prior, fact, rows]) = (op, args) else {
        return Err((27, 0));
    };
    let (mut policy, mut base, mut finding) = ([0; 5], [[0; 4]; 64], [0; 7]);
    read(budget, &mut policy, 0)?;
    let n = index::history(prior, &mut base, 1)?;
    read(fact, &mut finding, 2)?;
    let ops = readback::parse(rows)?;
    Ok(history(policy, &base[..n], finding, &ops)?.preview())
}
