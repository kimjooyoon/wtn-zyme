#[path = "../matched/fixture.rs"]
pub mod fixture;
#[path = "../rewards/model.rs"]
mod model;

use model::{Evidence, Journal};
use serde_json::{Value, from_value, json};
use sha2::{Digest, Sha256};
use std::env;
use std::fmt::Write;
use wtn_zyme::{
    Agent,
    book::{Event, Receipt},
    compile,
    flow::Flow,
};

type Key = (u64, u64);
type Call = (usize, Event, Receipt);

struct Trace {
    log: Vec<Call>,
    digest: Vec<u8>,
}

impl Trace {
    fn lean(&self) -> String {
        let calls = self
            .log
            .iter()
            .map(|(i, [o, w, a, n], r)| format!("⟨{i},⟨{o},{w},{a},{n}⟩,{r:?}⟩"))
            .collect::<Vec<_>>()
            .join(",");
        let n = self.log.len();
        let last = self.log.last().unwrap().2;
        format!("⟨{n},[{calls}],.inr ⟨[],{last:?},{n},{n}⟩⟩")
    }
}

struct Engine {
    agent: Agent,
    spec: Value,
    variants: Vec<u8>,
    packet: String,
    executions: usize,
}

impl Engine {
    fn new() -> Self {
        let mut agent = Agent::open(None).unwrap();
        let spec: Value = serde_json::from_str(include_str!("../../../streams/1.json")).unwrap();
        let job = &spec[5];
        assert_eq!(
            &spec.as_array().unwrap()[..5],
            json!([1, 4, [], 255, 0]).as_array().unwrap()
        );
        let ans = agent.request(&json!([19, job])).unwrap();
        let src: Vec<u8> = from_value(ans[1].clone()).unwrap();
        assert_eq!(ans, json!([19, src, 4, [], 0, []]));
        let plan = compile(&src).unwrap();
        assert_eq!(
            agent.request(&json!([4, src])).unwrap(),
            json!([4, plan.graph()])
        );
        assert_eq!(
            agent.request(&json!([12, src])).unwrap(),
            json!([12, plan.artifact()])
        );
        let packet = fixture::packet(&plan, &src, job);
        let variants = Flow::compile(&spec).unwrap().strategies();
        Self {
            agent,
            spec,
            variants,
            packet,
            executions: 0,
        }
    }

    fn replay(&mut self, events: &[Event], objective: usize) -> Trace {
        let frame = self.agent.request(&json!([38, events])).unwrap();
        assert_eq!(frame[0], 38);
        let rows: Vec<Receipt> = from_value(frame[1].clone()).unwrap();
        assert_eq!(rows.len(), events.len());
        let tuned = self
            .agent
            .request(&json!([43, self.spec, events, objective]))
            .unwrap();
        assert_eq!(tuned[0], 43);
        assert_eq!(tuned[4][0], objective);
        assert_eq!(tuned[4][4], json!([]));
        let ids: Vec<Value> = tuned[4][3]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e[0].clone())
            .collect();
        assert_eq!(json!(ids), json!(self.variants));
        assert!(ids.contains(&tuned[3]));
        let n = events.len();
        let last = rows.last().unwrap();
        let log: Vec<Call> = from_value(tuned[5][5].clone()).unwrap();
        assert_eq!(tuned[5], json!([41, [], last, n, n, log, tuned[3]]));
        assert_eq!(log.len(), n);
        let mut hash = Sha256::new();
        for (i, &call) in log.iter().enumerate() {
            assert_eq!(call, (i, events[i], rows[i]));
            for x in [i as u64].into_iter().chain(call.1).chain(call.2) {
                hash.update(x.to_le_bytes());
            }
        }
        for x in [n as u64, n as u64].into_iter().chain(*last) {
            hash.update(x.to_le_bytes());
        }
        let digest = hash.finalize().to_vec();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(tuned[4][2], hex);
        for &id in &self.variants {
            let other = self
                .agent
                .request(&json!([40, tuned[1], tuned[2], id, events]))
                .unwrap();
            assert_eq!(other, json!([41, [], last, n, n, log, id]));
            self.executions += 1;
        }
        Trace { log, digest }
    }
}

fn event(e: &Evidence) -> Event {
    let [_, _, _, payer, recipient, gross, _, _] = e.paid;
    [7, payer, recipient, gross]
}

fn key(e: &Evidence) -> Key {
    (e.paid[0], e.paid[1])
}

fn matches(log: &[Call], keys: &[Key], posts: &[Evidence]) -> bool {
    log.len() == keys.len()
        && keys.len() == posts.len()
        && log
            .iter()
            .zip(keys)
            .zip(posts)
            .all(|(((_, ev, row), &(source, id)), e)| {
                let [op, payer, recipient, gross] = *ev;
                let fee = gross.div_ceil(20);
                op == 7
                    && *row == e.row
                    && e.paid == [source, id, 1, payer, recipient, gross, fee, gross - fee]
            })
}

fn keys_lean(keys: &[Key]) -> String {
    format!(
        "[{}]",
        keys.iter()
            .map(|(source, id)| format!("({source},{id})"))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn assign(mut e: Evidence, question: u64, id: u64) -> Evidence {
    e.review[1] = question;
    e.review[2] = id;
    e.paid[1] = id;
    e
}

struct Funding {
    total: u64,
    amount: u64,
    fee: u64,
}

impl Funding {
    fn fixture() -> Self {
        let spec: Value =
            serde_json::from_str(include_str!("../../../ecosystem/equivalence/question.json"))
                .unwrap();
        let [pool, total]: [u64; 2] = from_value(spec["deposit"].clone()).unwrap();
        let amount = spec["review"][0].as_u64().unwrap();
        let fee = spec["expected"]["fees"][0].as_u64().unwrap();
        assert_eq!(spec["scope"]["receipt"], "text");
        assert_eq!(spec["scope"]["external_evidence"], 0);
        assert_eq!(spec["scope"]["live"], 0);
        assert_eq!(pool, 1);
        assert_eq!(spec["actors"][1], "pool");
        assert_eq!(spec["actors"][2], "mina");
        assert_eq!(
            spec["expected"]["paid"],
            json!([total - amount, amount - fee, 0, 0])
        );
        assert_eq!(fee, amount.div_ceil(20));
        let normalized = |i: usize| {
            let q = &spec["questions"][i];
            assert_eq!(q[0], format!("ocr{}", i + 1));
            assert_eq!(q[1], 2);
            assert_eq!(q[3], 1);
            q[2].as_str()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        assert_eq!(normalized(0), normalized(1));
        assert!(!normalized(0).is_empty());
        Self { total, amount, fee }
    }
}

#[derive(Default)]
struct Audit {
    cases: Vec<Value>,
    live: String,
    checks: usize,
    corruptions: usize,
}

impl Audit {
    fn witness(&mut self, name: &str, ty: &str, term: &str) {
        writeln!(
            self.live,
            "theorem {name} : {ty} := {term}\nrun_cmd Rewards.audit [``{name}]"
        )
        .unwrap();
        self.checks += 1;
    }

    fn run(&mut self, engine: &mut Engine, funding: &Funding, free: u64) {
        let earned = funding.total - free;
        let start = self.cases.len();
        let pre: Vec<Event> = [[3, 1, 0, free], [2, 1, 0, earned]]
            .into_iter()
            .filter(|e| e[3] > 0)
            .collect();
        let first = Evidence::new(free, earned, funding.amount);
        let mut oracle = Journal::new(free, earned).book;
        assert_eq!(oracle.apply(event(&first)).unwrap(), first.row);
        let second = Evidence {
            row: oracle.apply(event(&first)).unwrap(),
            ..first
        };
        let alias = assign(second, 2, 9);
        let other = assign(second, 4, 10);
        let raw = |a, b| [pre.as_slice(), &[event(&a), event(&b)]].concat();
        assert_eq!(raw(first, alias), raw(first, other));
        let reference = engine.replay(&raw(first, alias), 0);
        assert_eq!(reference.log.last().unwrap().2, second.row);
        let mut states = vec![];
        for (index, pair) in [
            [first, alias],
            [first, other],
            [assign(first, 4, 10), assign(second, 1, 9)],
        ]
        .into_iter()
        .enumerate()
        {
            let mut journal = Journal::new(free, earned);
            let before = journal.snapshot();
            let mut posts = vec![];
            let status = pair.map(|e| {
                let code = journal.record(e);
                if code == 0 {
                    posts.push(e)
                }
                code
            });
            assert_eq!(status, [0, if index == 0 { 2 } else { 0 }]);
            let ids: Vec<Key> = posts.iter().map(key).collect();
            let inputs: Vec<Event> = pre.iter().copied().chain(posts.iter().map(event)).collect();
            let trace = engine.replay(&inputs, index);
            let log = &trace.log[pre.len()..];
            assert!(matches(log, &ids, &posts));
            let mut wrong = ids.clone();
            wrong[0].0 += 1;
            assert!(!matches(log, &wrong, &posts));
            assert!(!matches(log, &ids[1..], &posts));
            let mut swapped = ids.clone();
            if swapped.len() == 2 {
                swapped.reverse()
            } else {
                swapped[0].1 += 1
            }
            assert!(!matches(log, &swapped, &posts));
            self.corruptions += 3;
            let after = journal.snapshot();
            let count = posts.len() as u64;
            assert_eq!(after[0] + after[1], funding.total - count * funding.amount);
            assert_eq!(after[2] + after[3], count * (funding.amount - funding.fee));
            assert_eq!(after[8] + after[9], count * funding.fee);
            assert_eq!(after[11], count);
            if index == 0 {
                assert_ne!(trace.log, reference.log);
                assert_eq!(&reference.log[..trace.log.len()], trace.log);
            } else {
                assert_eq!(trace.log, reference.log);
                assert_eq!(trace.digest, reference.digest);
            }
            states.push(after);
            let id = self.cases.len();
            let attempts = pair.map(Evidence::lean).join(",");
            writeln!(
                self.live,
                "def c{id} : Capture := ⟨1,{},[{attempts}],{status:?},{},{},{after:?}⟩",
                fixture::events(&pre),
                keys_lean(&ids),
                trace.lean()
            )
            .unwrap();
            self.witness(
                &format!("capture{id}"),
                &format!("c{id}.Verified packet"),
                "verified compiledPacket.1 compiledPacket.2 (by decide +kernel)",
            );
            let cases = format!(
                "{{c{id} with ids := {}}}.checked = false",
                keys_lean(&swapped)
            );
            self.witness(
                &format!("reject{id}"),
                &cases,
                &format!("reject_key c{id} _ (by decide +kernel) (by decide +kernel)"),
            );
            self.cases.push(json!([
                free,
                index,
                pair.map(|e| json!([e.review, e.paid, e.row])),
                status,
                ids,
                before,
                after,
                trace.log,
                trace.digest,
                reference.digest
            ]));
        }
        assert_ne!(states[0], states[1]);
        assert_eq!(states[1], states[2]);
        let a = start;
        let b = a + 1;
        let c = a + 2;
        self.witness(&format!("alias{start}"),
           &format!("events c{a}.attempts = events c{b}.attempts ∧ c{a}.trace ≠ c{b}.trace ∧ c{a}.balances ≠ c{b}.balances ∧ c{b}.trace = c{c}.trace ∧ c{b}.ids ≠ c{c}.ids ∧ c{b}.balances = c{c}.balances"),"by decide +kernel");
    }
}

fn main() {
    let mut engine = Engine::new();
    let mut audit = Audit::default();
    writeln!(
        audit.live,
        "import BoundReceipt\nnamespace RewardFlow\ndef packet : Zyme.Packet := {}",
        engine.packet
    )
    .unwrap();
    audit.witness(
        "compiledPacket",
        "Zyme.check packet = some () ∧ Adaptive.Direct.detects packet 4 [] 255 = true",
        "by decide +kernel",
    );
    let funding = Funding::fixture();
    for free in [
        0,
        funding.fee,
        funding.fee + 1,
        funding.fee + 2,
        funding.total,
    ] {
        audit.run(&mut engine, &funding, free)
    }
    audit.live.push_str("end RewardFlow\n");
    if env::args().nth(2).as_deref() == Some("1") {
        std::fs::write(env::var_os("FLOW_CASES").unwrap(), audit.live).unwrap();
    }
    let mut report = json!({"rust":{"cases":audit.cases.len(),"pairs":audit.cases.len()/3,"restored":engine.executions,
        "corruptions":audit.corruptions,"witnesses":audit.checks}});
    let selected = env::args().nth(1).unwrap_or_default();
    if !selected.is_empty() {
        report["selected"] = audit.cases[selected.parse::<usize>().unwrap()].clone()
    }
    println!("{report}");
}
