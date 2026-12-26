mod gate;
#[cfg(kernel)]
mod live;
use gate::{Product, Reject, attempts, verify};
use serde_json::{Value, json};
use std::env;
use wtn_zyme::Agent;

fn list(x: &Value) -> &[Value] {
    x.as_array().unwrap()
}
fn number(x: &Value) -> u64 {
    x.as_u64().unwrap()
}

fn rows(spec: &Value) -> Vec<Value> {
    if let Some(size) = spec["square"].as_u64() {
        let mut out = vec![json!([[1], 2])];
        out.extend((3..size + 2).map(|i| json!([[i], i * i])));
        assert_eq!(out.len(), size as usize);
        out
    } else if let Some(n) = spec["repeat"].as_u64() {
        (0..n)
            .flat_map(|_| list(&spec["rows"]).iter().cloned())
            .collect()
    } else {
        list(spec).to_vec()
    }
}

struct Trial {
    seed: Vec<Value>,
    xs: Vec<Value>,
    budget: u64,
    raw: Value,
}

fn anchor(agent: &mut Agent) -> u64 {
    let out = agent.tool(&json!({"remaining":65536,"call":"events","take":0}));
    assert_eq!(out["n"], 8);
    number(&out["ref"])
}

fn execute(agent: &mut Agent, cfg: &Value, spec: &Value) -> Trial {
    let seed = rows(&cfg["seed"][number(&spec[0]) as usize]);
    let xs = rows(&cfg["checks"][number(&spec[1]) as usize]);
    let budget = number(&spec[2]);
    let frame = json!([35, seed, xs, cfg["constants"], cfg["operators"], budget]);
    let before = anchor(agent);
    let raw = match agent.request(&frame) {
        Ok(reply) => reply,
        Err((e, i)) => json!([e, i]),
    };
    let original = agent.tool(&json!({"get":before,"remaining":65536,"take":0}));
    assert_eq!(original["ref"], before);
    assert_eq!(original["n"], 8);
    assert_eq!(anchor(agent), before + 1);
    Trial {
        seed,
        xs,
        budget,
        raw,
    }
}

impl Trial {
    fn validate(&self, spec: &Value) -> Option<Product> {
        let reply = &self.raw;
        if reply[0] != 35 {
            assert_eq!(reply, &spec[3]);
            assert!(list(&spec[4]).is_empty());
            return None;
        }
        let history = list(&reply[1]);
        assert!(!history.is_empty());
        assert!(history.len() <= 17 - self.seed.len());
        let mut left = self.budget;
        for (i, round) in history.iter().enumerate() {
            let tried = attempts(&round[0]).unwrap();
            assert!(tried > 0 && tried <= left);
            left -= tried;
            assert_eq!(json!([tried, round[2]]), spec[4][i]);
            if round[1].is_null() {
                assert_eq!(i + 1, history.len());
                assert!(round[2].is_null());
                assert_eq!(reply[2], json!([-1, 32, tried]));
            } else {
                assert_eq!(round[1].as_str().unwrap().len(), 64);
                if i + 1 < history.len() {
                    assert!(left > 0 && self.seed.len() + i < 16);
                    assert!(number(&round[2][0]) < self.xs.len() as u64);
                }
            }
        }
        assert_eq!(history.len(), list(&spec[4]).len());
        let checked = verify(&self.seed, &self.xs, self.budget, reply);
        if reply[2][0] == -1 {
            assert_eq!(reply[2], spec[3]);
            assert_eq!(checked.err(), Some(Reject::Search));
            let last = history.last().unwrap();
            if !last[1].is_null() {
                assert!(!last[2].is_null());
                assert!(left == 0 || self.seed.len() + history.len() == 17);
                assert_eq!(reply[2], json!([-1, 32, self.budget - left]));
            }
            None
        } else {
            assert_eq!(json!([reply[2][0], reply[2][1]]), spec[3]);
            let plan = checked.unwrap();
            assert_eq!(plan.history.len(), self.seed.len() + history.len() - 1);
            assert_eq!(plan.history[..self.seed.len()], self.seed);
            Some(plan)
        }
    }

    fn controls(&self) -> usize {
        assert_eq!(self.xs.len(), 1024);
        let mut n = 0;
        let mut fail = |raw: &Value, xs: &[Value], budget: u64, reason: Reject| {
            assert_eq!(verify(&self.seed, xs, budget, raw).err(), Some(reason));
            n += 1;
        };
        let mut bad = self.raw.clone();
        bad[2] = json!([-1, 32, 0]);
        fail(&bad, &self.xs, self.budget, Reject::Search);
        let mut bad = self.raw.clone();
        bad[2][3] = json!("0");
        fail(&bad, &self.xs, self.budget, Reject::Identity);
        bad[1][2][1] = json!("0");
        fail(&bad, &self.xs, self.budget, Reject::Identity);
        let mut bad = self.raw.clone();
        bad[1][0][2][0] = json!(1024);
        fail(&bad, &self.xs, self.budget, Reject::History);
        let mut bad = self.raw.clone();
        bad[1][0][2][1] = json!([0, 9]);
        fail(&bad, &self.xs, self.budget, Reject::History);
        let mut bad = self.raw.clone();
        bad[2][2][6].as_array_mut().unwrap().swap(2, 3);
        fail(&bad, &self.xs, self.budget, Reject::History);
        let mut bad = self.raw.clone();
        bad[1][0][0][0][3] = json!(1);
        fail(&bad, &self.xs, self.budget, Reject::Accounting);
        fail(&self.raw, &self.xs, 486, Reject::Accounting);
        let mut xs = self.xs.clone();
        xs[1023][1] = json!(0);
        fail(
            &self.raw,
            &xs,
            self.budget,
            Reject::Mismatch(1023, json!([0, 1025 * 1025])),
        );
        xs[63][1] = json!(1);
        fail(
            &self.raw,
            &xs,
            self.budget,
            Reject::Mismatch(63, json!([0, 65 * 65])),
        );
        xs[1023][1] = json!(false);
        fail(&self.raw, &xs, self.budget, Reject::Row(1023));
        n
    }
}

fn main() {
    let cfg: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let selected = env::args()
        .nth(1)
        .filter(|v| !v.is_empty())
        .map(|v| v.parse::<usize>().unwrap_or_else(|_| std::process::exit(2)));
    let mut agent = Agent::open(None).unwrap();
    let mut detail = None;
    let cases = list(&cfg["cases"]);
    if selected.is_some_and(|i| i >= cases.len()) {
        std::process::exit(2)
    }
    #[cfg(kernel)]
    let mut proof = live::Proof::new();
    let mut tally = [0usize; 8];
    for (i, spec) in cases.iter().enumerate() {
        let trial = execute(&mut agent, &cfg, spec);
        let product = trial.validate(spec);
        #[cfg(kernel)]
        proof.compare(&trial, &cfg);
        if let Some(ref p) = product {
            tally[0] += 1;
            tally[1] += trial.xs.len();
            tally[2] += p.history.len();
            tally[3] += p.history.len() - trial.seed.len();
            if trial.xs.len() == 1024 {
                tally[4] += trial.controls()
            }
        } else if trial.raw[0] == 35 {
            tally[5] += 1;
            tally[6] += usize::from(list(&trial.raw[1]).last().unwrap()[2].is_null());
        } else {
            tally[7] += 1
        }
        if selected == Some(i) {
            let certificate = product
                .as_ref()
                .map(|p| json!({"job":p.job,"src":p.src,"history":p.history}));
            detail = Some(
                json!({"case":i,"seed":trial.seed,"checks":trial.xs.len(),"budget":trial.budget,
                "terminal":spec[3],"rounds":spec[4],"accepted":certificate}),
            );
        }
    }
    let [
        accepted,
        checks,
        training,
        repairs,
        controls,
        failures,
        null_miss,
        rejected,
    ] = tally;
    let mut summary = json!({"v":1,"scope":"checked","rust":{"cases":cases.len(),"accepted":accepted,"checks":checks,
        "training":training,"repairs":repairs,"controls":controls,"failures":failures,"null_miss":null_miss,
        "rejected":rejected,"ref_delta":0}});
    assert_eq!(summary["rust"], cfg["rust"]);
    #[cfg(kernel)]
    {
        summary["kernel"] = proof.finish();
        assert_eq!(summary["kernel"], cfg["kernel"]["expected"]);
    }
    if let Some(v) = detail {
        summary["evidence"] = v
    }
    println!("{summary}");
}
