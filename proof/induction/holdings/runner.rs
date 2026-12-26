#[path = "../matched/fixture.rs"]
pub mod fixture;
mod live;
mod oracle;
#[path = "../matched/transport.rs"]
pub mod transport;
mod wire;

use fixture::{Input, compiled, program};
use oracle::Oracle;
use serde_json::{Value, from_value, json};
use std::env;
use wtn_zyme::{Agent, book::Event};

type Item = (u16, u32, u32);
type Reading = (u64, u64, Option<u16>, Vec<Item>);

struct Walk {
    actor: u16,
    start: Option<u16>,
    pages: Vec<(Option<u16>, Reading)>,
}

impl Walk {
    fn new(row: &[u16]) -> Self {
        assert!((1..=2).contains(&row.len()));
        Self {
            actor: row[0],
            start: row.get(1).copied(),
            pages: vec![],
        }
    }

    fn query(&self) -> Option<Vec<u16>> {
        let from = match self.pages.last() {
            None => self.start,
            Some((_, row)) => Some(row.2?),
        };
        let mut query = vec![self.actor];
        query.extend(from);
        Some(query)
    }

    fn evidence(&self, i: usize) -> Value {
        let pages = self
            .pages
            .iter()
            .map(|(_, r)| json!([r.3.len(), r.3.first(), r.3.last(), r.2]))
            .collect::<Vec<_>>();
        let first = &self.pages[0].1;
        json!([i, self.actor, self.start, first.0, first.1, pages])
    }
}

struct Case {
    job: Value,
    inputs: Vec<Input>,
    events: Vec<Event>,
    oracle: Oracle,
}

impl Case {
    fn read(&self, agent: &mut Agent, query: &Value) -> Result<Value, wtn_zyme::Fault> {
        let direct = agent.request(&json!([57, self.events, query]));
        let compiled = agent.request(&json!([57, self.job, self.inputs, query]));
        assert!(direct == compiled);
        let mut answer = compiled?;
        assert_eq!(answer[0], 57);
        assert_eq!(answer.as_array().unwrap().len(), 2);
        Ok(answer[1].take())
    }

    fn errors(&self, agent: &mut Agent, denied: &[Event]) {
        let mut events = self.events.clone();
        events.extend_from_slice(denied);
        let mut inputs = self.inputs.clone();
        inputs.extend(denied.iter().map(|&[op, who, id, n]| [op, who, id, 0, n]));
        let reject = Err((7, self.events.len() + 1));
        assert_eq!(agent.request(&json!([57, events, [[0]]])), reject);
        assert_eq!(agent.request(&json!([57, self.job, inputs, [[0]]])), reject);
        assert_eq!(self.read(agent, &json!([])), Err((4, 0)));
        for bad in [
            json!([65536]),
            json!([0, 65536]),
            json!([]),
            json!([0, 0, 0]),
            json!([0, null]),
        ] {
            assert_eq!(
                self.read(agent, &json!([[0], [64], bad, [65536]])),
                Err((27, 2))
            );
        }
    }

    fn walk(&self, agent: &mut Agent, scope: &Value) -> Vec<Walk> {
        let mut starts: Vec<Vec<u16>> = from_value(scope["starts"].clone()).unwrap();
        let tails: Vec<(u16, usize)> = from_value(scope["tails"].clone()).unwrap();
        starts.extend(tails.iter().map(|&(a, n)| vec![a, self.oracle.tail(a, n)]));
        let mut walks: Vec<_> = starts.iter().map(|s| Walk::new(s)).collect();
        loop {
            let queries: Vec<_> = walks.iter().filter_map(Walk::query).collect();
            if queries.is_empty() {
                return walks;
            }
            let actual = self.read(agent, &json!(queries)).unwrap();
            let rows: Vec<Reading> = from_value(actual).unwrap();
            assert_eq!(rows.len(), queries.len());
            for (w, row) in walks.iter_mut().filter(|w| w.query().is_some()).zip(rows) {
                let cursor = w.query().unwrap().get(1).copied();
                assert_eq!(row, self.oracle.query(w.actor, cursor));
                assert!(w.pages.len() <= self.oracle.size() / 50);
                w.pages.push((cursor, row));
            }
        }
    }
}

fn main() {
    let scope: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    assert_eq!(scope["contract"]["page"], wtn_zyme::book::held::PAGE);
    let mut agent = Agent::open(None).unwrap();
    let (plan, src, job) = program(&mut agent);
    let (inputs, events) = compiled(&plan, &oracle::history(&scope));
    let oracle = Oracle::new(&mut agent, &events);
    let case = Case {
        job,
        inputs,
        events,
        oracle,
    };
    let denied: Vec<Event> = from_value(scope["bad"].clone()).unwrap();
    case.errors(&mut agent, &denied);
    let walks = case.walk(&mut agent, &scope);
    let bytes = wire::compare(&mut agent, &case.events, &denied, &walks);
    let pages: Vec<_> = walks
        .iter()
        .flat_map(|w| w.pages.iter().map(|p| &p.1))
        .collect();
    let info = json!({
        "events":case.events.len(),"offers":case.events.iter().filter(|e|e[0]==5).count(),
        "held":case.oracle.size(),"walks":walks.len(),"pages":pages.len(),
        "items":pages.iter().map(|p|p.3.len()).sum::<usize>(),
        "bytes":bytes,"bridge_reads":6,"rejected_writes":2
    });
    assert_eq!(info, scope["rust"]);
    let mut report = json!({"rust":info});
    let select = env::args().nth(1).unwrap_or_default();
    if !select.is_empty() {
        let i: usize = select.parse().unwrap();
        let Some(w) = walks.get(i) else {
            std::process::exit(2)
        };
        report["selected"] = w.evidence(i);
    }
    if env::args().nth(2).as_deref() == Some("1") {
        live::write(&case, &plan, &src, &walks);
    }
    println!("{report}");
}
