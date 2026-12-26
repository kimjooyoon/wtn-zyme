#[cfg(extended)]
mod live;
mod packet;
mod scope;

use packet::Request;
use scope::Scope;
use serde_json::{Value, from_value, json};
use std::{env, fs};
use wtn_zyme::{
    Agent, Fault, Plan,
    book::{Book, Event, MAX_EVENTS, Receipt},
    compile,
};

type R<T> = Result<T, Fault>;
type Revision = [u8; 32];
type Rows = Vec<Vec<u64>>;
const REV: Revision = [37; 32];
const LANES: usize = 64;

struct Product {
    #[cfg(extended)]
    job: Rows,
    code: Vec<u8>,
    plan: Plan,
}

fn list(x: &Value) -> &[Value] {
    x.as_array().unwrap()
}
fn index(x: &Value) -> usize {
    x.as_u64().unwrap() as usize
}

fn inputs(spec: &Value) -> Rows {
    if let Some(rows) = spec.get("rows") {
        return from_value(rows.clone()).unwrap();
    }
    let mut xs = vec![from_value(spec["row"].clone()).unwrap(); index(&spec["count"])];
    if let Some(updates) = spec.get("set") {
        for delta in list(updates) {
            xs[index(&delta[0])] = from_value(delta[1].clone()).unwrap();
        }
    }
    xs
}

impl Product {
    fn new(agent: &mut Agent, base: &Value) -> Self {
        let job = if let Some(path) = base.as_str() {
            assert_eq!(path, "bridge/program.json");
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
        } else {
            base.clone()
        };
        let packet = agent.request(&json!([19, job])).unwrap();
        let code = from_value::<Vec<u8>>(packet[1].clone()).unwrap();
        let plan = compile(&code).unwrap();
        assert_eq!(packet, json!([19, code, plan.arity(), [], 0, []]));
        assert_eq!(
            agent.request(&json!([4, code])).unwrap(),
            json!([4, plan.graph()])
        );
        assert_eq!(
            agent.request(&json!([12, code])).unwrap(),
            json!([12, plan.artifact()])
        );
        Self {
            #[cfg(extended)]
            job: from_value(job[3].clone()).unwrap(),
            code,
            plan,
        }
    }
    fn serial(&self, rows: &Rows) -> R<Vec<Event>> {
        if !(1..=MAX_EVENTS).contains(&rows.len()) {
            return Err((4, rows.len()));
        }
        let mut kernel = self.plan.kernel().unwrap();
        kernel.check_events(rows.len())?;
        if let Some(i) = rows.iter().position(|row| row.len() != self.plan.arity()) {
            return Err((25, i));
        }
        let mut events = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let slow = self.plan.eval_with(row, &[]).map(|ys| {
                assert_eq!(ys.len(), 4);
                std::array::from_fn(|j| {
                    assert_eq!(ys[j][0], 0);
                    ys[j][1].as_u64().unwrap()
                })
            });
            let actual = kernel.apply(row).map(|v| Event::try_from(v).unwrap());
            assert_eq!(actual, slow);
            let event = actual.map_err(|(c, j)| (c, if row.is_empty() { j } else { i }))?;
            events.push(event);
        }
        Ok(events)
    }
}

fn parse(frame: &Value, mode: u8, expected: Option<Revision>) -> (R<Vec<Event>>, bool) {
    let bytes = serde_json::to_vec(frame).unwrap();
    let direct = Request::direct(&bytes);
    let fast = direct.is_some();
    let extract = |r: Request| {
        assert_eq!((r.mode, r.expected, r.extended), (mode, expected, false));
        r.events
    };
    let baseline = Request::parse(serde_json::from_slice(&bytes).unwrap()).map(extract);
    let actual = direct
        .unwrap_or_else(|| Request::parse(serde_json::from_slice(&bytes).unwrap()))
        .map(extract);
    assert!(
        actual == baseline,
        "{:?}",
        (
            mode,
            bytes.len(),
            actual.as_ref().err(),
            baseline.as_ref().err()
        )
    );
    (actual, fast)
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Observation {
    audit: [u64; 8],
    rows: Vec<Receipt>,
}

fn observe<const C: bool>(book: &Book<64, C>, qs: &[Event]) -> Observation {
    let n = book.len();
    let audit = book.audit(1);
    let rows = qs.iter().map(|&q| book.observe(q)).collect();
    assert_eq!((n, audit), (book.len(), book.audit(1)));
    Observation { audit, rows }
}

fn scope(cfg: &Value, spec: &Value) -> Scope {
    let mut values: Vec<u64> = from_value(cfg["access"].clone()).unwrap();
    if let Some(mask) = spec.get("mask") {
        values[0] = mask.as_u64().unwrap()
    }
    let s = Scope::parse("3", &values.iter().map(u64::to_string).collect::<Vec<_>>()).unwrap();
    assert!(s.writable() || values[0] == 3);
    assert_eq!(s.remaining, values[7]);
    s
}

fn authorize(window: &Scope, events: R<Vec<Event>>) -> R<Vec<Event>> {
    let req = Request {
        mode: 3,
        expected: Some(REV),
        extended: false,
        events: events?,
    };
    window.authorize(&req)?;
    Ok(req.events)
}

struct Ledger {
    full: Book<64, false>,
    small: Book<64, true>,
}

impl Ledger {
    fn new(seed: &[Event]) -> Self {
        let mut book = Self {
            full: Book::default(),
            small: Book::default(),
        };
        for &e in seed {
            assert_eq!(book.apply(e)[0], 1);
        }
        book
    }
    fn read(&self, qs: &[Event]) -> Observation {
        let actual = observe(&self.small, qs);
        assert_eq!(actual, observe(&self.full, qs));
        actual
    }
    fn apply(&mut self, e: Event) -> Receipt {
        let actual = self.small.apply(e).unwrap();
        assert_eq!(actual, self.full.apply(e).unwrap());
        actual
    }
}

struct Suite {
    #[cfg(extended)]
    proof: live::Proof,
    config: Value,
    agent: Agent,
    products: Vec<Product>,
    seed: Vec<Event>,
    qs: Vec<Event>,
    rows: usize,
    quick: usize,
    rejected: usize,
    committed: usize,
    refused: usize,
    receipts: usize,
    denied: usize,
}

impl Suite {
    fn new() -> Self {
        let config: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
        let mut agent = Agent::open(None).unwrap();
        let products: Vec<Product> = list(&config["programs"])
            .iter()
            .map(|v| Product::new(&mut agent, v))
            .collect();
        let seed: Vec<Event> = from_value(config["seed"].clone()).unwrap();
        let qs: Vec<Event> = from_value(config["probes"].clone()).unwrap();
        let (typed, fast) = parse(&json!([0, qs]), 0, None);
        assert_eq!(typed.unwrap(), qs);
        assert!(fast);
        let scope = Scope::parse("0", &[]).unwrap();
        assert!(!scope.writable());
        scope
            .authorize(&Request {
                mode: 0,
                expected: None,
                events: qs.clone(),
                extended: false,
            })
            .unwrap();
        Self {
            #[cfg(extended)]
            proof: live::Proof::new(&config, &products, &seed, &qs),
            config,
            agent,
            products,
            seed,
            qs,
            rows: 0,
            quick: 0,
            rejected: 0,
            committed: 0,
            refused: 0,
            receipts: 0,
            denied: 0,
        }
    }

    fn trial(&mut self, id: usize, want: bool) -> Option<Value> {
        let spec = &self.config["cases"][id];
        let p = index(&spec["p"]);
        let product = &self.products[p];
        let xs = inputs(spec);
        assert_eq!(self.config["limits"]["lanes"], LANES);
        let parsed = product.serial(&xs);
        let mut count = 0;
        for mode in [1, 3] {
            let (actual, fast) = parse(&json!([mode, REV, product.code, xs]), mode, Some(REV));
            assert_eq!(actual, parsed, "{id}");
            count += usize::from(fast);
        }
        assert!(count == 0 || count == 2);
        let direct = count == 2;
        assert_eq!(
            !direct,
            list(&self.config["fallback"])
                .iter()
                .any(|n| index(n) == id)
        );
        self.rows += xs.len();
        self.quick += count;
        let fault = parsed.as_ref().err().copied();
        assert_eq!(json!(fault), spec["fault"], "{id}");
        self.rejected += usize::from(fault.is_some());
        let window = scope(&self.config, spec);
        #[cfg(extended)]
        self.proof.response(id, p, &xs, &parsed);
        let accepted = authorize(&window, parsed);
        let denied = accepted
            .as_ref()
            .err()
            .and_then(|&(code, i)| (code == 18).then_some(i));
        assert_eq!(spec["denied"], json!(denied));
        self.denied += usize::from(denied.is_some());
        let mut book = Ledger::new(&self.seed);
        let before = book.read(&self.qs);
        assert_eq!(json!(before.audit), self.config["initial"]);
        let events = match accepted {
            Ok(events) => events,
            Err(err) => {
                assert_eq!(Some(err), fault.or(denied.map(|i| (18, i))));
                vec![]
            }
        };
        let mut writes = Vec::new();
        let mut receipts = Vec::new();
        for &event in &events {
            let result = book.apply(event);
            if result[0] == 1 && event[0] >= 2 {
                writes.push(event);
            }
            if result[0] == 0 {
                self.refused += 1;
                assert_eq!(result, [0; 11]);
            }
            receipts.push(result);
        }
        self.receipts += receipts.len();
        self.committed += writes.len();
        let after = book.read(&self.qs);
        #[cfg(extended)]
        self.proof
            .record(id, spec, &before, &receipts, &writes, &after);
        assert_eq!(book.small.len(), self.seed.len() + events.len());
        if events.is_empty() {
            assert!(fault.is_some() || denied.is_some());
            assert_eq!(after, before);
        } else {
            assert_eq!(events.len(), xs.len());
            assert_eq!(json!(after.audit), spec["audit"]);
            assert_eq!(
                json!([&after.rows[0][1..3], &after.rows[1][1..3]]),
                spec["balances"]
            );
        }
        let mut replay = Ledger::new(&self.seed);
        for &write in &writes {
            assert_eq!(replay.apply(write)[0], 1);
        }
        assert_eq!(replay.read(&self.qs), after);
        let sequence = [self.seed.as_slice(), &self.qs, &events, &self.qs].concat();
        let oracle = self.agent.request(&json!([38, sequence])).unwrap();
        assert_eq!(oracle[0], 38);
        let answer: Vec<Receipt> = from_value(oracle[1].clone()).unwrap();
        assert_eq!(
            &answer[self.seed.len()..],
            [&before.rows[..], &receipts, &after.rows].concat()
        );
        want.then(||json!({"id":id,"spec":spec,"direct":direct,"graph":product.plan.graph(),"fault":fault,"denied":denied,
            "before":[before.audit,before.rows],"after":[after.audit,after.rows],"writes":writes.len(),"receipts":receipts.len()}))
    }

    fn run(mut self) -> Value {
        let selector = env::args()
            .nth(1)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<usize>().unwrap_or_else(|_| std::process::exit(2)));
        let total = list(&self.config["cases"]).len();
        if selector.is_some_and(|id| id >= total) {
            std::process::exit(2);
        }
        let mut evidence = None;
        for i in 0..total {
            if let Some(data) = self.trial(i, selector == Some(i)) {
                evidence = Some(data);
            }
        }
        let mut output = json!({"v":1,"scope":"eventframe","rust":{"programs":self.products.len(),"cases":total,"rows":self.rows,"direct":self.quick,"frames":total*2,"faults":self.rejected,"denied":self.denied,"writes":self.committed,"invalid":self.refused,"receipts":self.receipts,"snapshots":total*2}});
        assert_eq!(output["rust"], self.config["observed"]);
        #[cfg(extended)]
        {
            output["stress"] = live::stress(&mut self.agent, &self.products[1], &self.config);
            output["kernel"] = self.proof.finish(&self.config);
            assert_eq!(output["kernel"], self.config["extended"]["expected"]);
        }
        if let Some(data) = evidence {
            output["evidence"] = data;
        }
        output
    }
}

fn main() {
    println!("{}", Suite::new().run())
}
