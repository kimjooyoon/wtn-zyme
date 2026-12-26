mod host;
mod live;
use host::Host;
use serde_json::{Value, from_value, json};
use std::{env, fs};
use wtn_zyme::{Agent, Fault, Plan, book::Event, compile};

type Access = [u64; 10];
type Fields = (u64, Option<u64>);
type Input = [u64; 5];
type Case = (Vec<(usize, Event)>, Vec<(usize, u64)>, bool, Option<Fault>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct View {
    fields: Vec<Fields>,
    totals: [u64; 3],
}

struct Capture {
    before: usize,
    version: usize,
    access: Access,
    inputs: Vec<Input>,
    events: Vec<Event>,
    fault: Option<Fault>,
    after: usize,
    old: View,
    new: View,
}

fn program(agent: &mut Agent) -> (Plan, Vec<u8>, Value) {
    let job: Value = serde_json::from_str(include_str!("../../../bridge/program.json")).unwrap();
    let frame = agent.request(&json!([19, job])).unwrap();
    let code: Vec<u8> = from_value(frame[1].clone()).unwrap();
    assert_eq!(frame, json!([19, code, 5, [], 0, []]));
    let plan = compile(&code).unwrap();
    assert_eq!(
        agent.request(&json!([4, code])).unwrap(),
        json!([4, plan.graph()])
    );
    assert_eq!(
        agent.request(&json!([12, code])).unwrap(),
        json!([12, plan.artifact()])
    );
    (plan, code, job)
}

fn compiled(plan: &Plan, runs: &[(usize, Event)]) -> (Vec<Input>, Vec<Event>) {
    let requested: Vec<Event> = runs
        .iter()
        .flat_map(|(n, e)| std::iter::repeat_n(*e, *n))
        .collect();
    let inputs: Vec<_> = requested
        .iter()
        .map(|&[op, who, arg, n]| [op, who, arg, n / 2, n - n / 2])
        .collect();
    let mut kernel = plan.kernel().unwrap();
    kernel.check_events(inputs.len()).unwrap();
    let mut events = vec![[0; 4]; inputs.len()];
    kernel
        .batch(inputs.as_flattened(), events.as_flattened_mut())
        .unwrap();
    assert_eq!(events, requested);
    for (x, e) in inputs.iter().zip(&events) {
        assert_eq!(kernel.apply(x).unwrap(), e);
        assert_eq!(plan.eval_with(x, &[]).unwrap(), e.map(|v| json!([0, v])));
    }
    (inputs, events)
}

fn main() {
    let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let protocol: Value =
        serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    assert_eq!(
        protocol["matched"]["snapshot"]["cache"],
        json!([64, 512, "snapshot"])
    );
    assert_eq!(protocol["matched"]["add"]["policy"], "atomic");
    let cases: Vec<Case> = from_value(spec["cases"].clone()).unwrap();
    let ids: Vec<u16> = from_value(spec["ids"].clone()).unwrap();
    let base: Access = from_value(spec["access"].clone()).unwrap();
    let hosts = [Host::new(70), Host::new(72)];
    let mut agent = Agent::open(None).unwrap();
    let (plan, code, job) = program(&mut agent);
    let mut log = vec![];
    let mut fields = host::observe(&hosts, &log, &ids, &mut agent);
    let mut previous = None;
    let mut accepted = 0;
    let mut total = 0;
    let mut counts = [0; 3];
    let mut evidence = vec![];
    for (i, (runs, delta, stale, want)) in cases.iter().enumerate() {
        let mut access = base;
        for &(idx, n) in delta {
            access[idx] = n;
        }
        let (inputs, events) = compiled(&plan, runs);
        let before = log.len();
        let rev = if *stale { previous.unwrap() } else { before };
        let result = host::write(&hosts, &log, &log[..rev], access, &events);
        assert_eq!(result, *want, "{i}");
        total += events.len();
        match result {
            None => {
                previous = Some(before);
                log.extend_from_slice(&events);
                accepted += 1
            }
            Some((7, _)) => counts[0] += 1,
            Some((18, _)) => counts[1] += 1,
            Some((19, 0)) => counts[2] += 1,
            _ => unreachable!(),
        }
        let after = host::observe(&hosts, &log, &ids, &mut agent);
        if result.is_some() {
            assert_eq!(fields, after);
        }
        evidence.push(Capture {
            before,
            version: rev,
            access,
            inputs,
            events,
            fault: result,
            after: log.len(),
            old: fields,
            new: after.clone(),
        });
        fields = after;
    }
    let n = cases.len();
    let summary = json!({"cases":n,"events":total,"added":log.len(),"commits":accepted,
        "denials":counts,"writes":2*n,"reads":2*(n+1)*ids.len()});
    assert_eq!(summary, spec["rust"]);
    let mut report = json!({"rust":summary});
    let selected = env::args().nth(1).unwrap_or_default();
    if !selected.is_empty() {
        let i: usize = selected.parse().unwrap();
        let Some(row) = evidence.get(i) else {
            std::process::exit(2)
        };
        let k = row.fault.map_or(row.events.len() - 1, |v| v.1);
        let actor = ids
            .iter()
            .position(|&id| u64::from(id) == row.events[k][1])
            .unwrap();
        report["selected"] = json!([
            i,
            row.before,
            row.version,
            row.fault,
            row.after,
            k,
            row.inputs[k],
            row.events[k],
            row.old.fields[actor],
            row.new.fields[actor],
            row.access,
            row.old.totals,
            row.new.totals
        ]);
    }
    if env::args().nth(2).as_deref() == Some("1") {
        live::write(&plan, &code, &job, &ids, &evidence, &log);
    }
    println!("{report}");
}
