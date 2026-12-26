use serde_json::{Value, from_value, json};
use wtn_zyme::{Agent, Fault, Plan, book::Event, compile};

pub type Access = [u64; 10];
pub type Fields = (u64, Option<u64>);
pub type Input = [u64; 5];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub fields: Vec<Fields>,
    pub totals: [u64; 3],
}

pub struct Capture {
    pub before: usize,
    pub version: usize,
    pub access: Access,
    pub inputs: Vec<Input>,
    pub events: Vec<Event>,
    pub fault: Option<Fault>,
    pub after: usize,
    pub old: View,
    pub new: View,
}

pub fn program(agent: &mut Agent) -> (Plan, Vec<u8>, Value) {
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

pub fn compiled(plan: &Plan, runs: &[(usize, Event)]) -> (Vec<Input>, Vec<Event>) {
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

type Label = (u64, u64, u64, u64, u64, Vec<u64>);

pub fn packet(plan: &Plan, src: &[u8], job: &Value) -> String {
    let artifact = plan.artifact();
    let instructions: Vec<Vec<u64>> = from_value(job[3].clone()).unwrap();
    let code: Vec<Vec<u64>> = from_value(artifact[2].clone()).unwrap();
    let roots: Vec<Vec<u64>> = from_value(artifact[3].clone()).unwrap();
    let nodes: Vec<Label> = from_value(artifact[5][2].clone()).unwrap();
    let sinks: Vec<u64> = from_value(artifact[5][3].clone()).unwrap();
    assert_eq!(
        artifact,
        json!([4, [], code, roots, [], [1, 0, nodes, sinks]])
    );
    assert_eq!(job, &json!([1, 0, [], instructions]));
    format!(
        "⟨{instructions:?},{src:?},{},{code:?},{roots:?},{nodes:?},{sinks:?}⟩",
        plan.arity()
    )
}

pub fn events(rows: &[Event]) -> String {
    let cells = rows
        .iter()
        .map(|[op, a, b, n]| format!("⟨{op},{a},{b},{n}⟩"))
        .collect::<Vec<_>>();
    format!("[{}]", cells.join(","))
}

pub fn fields(view: &View) -> String {
    let values = view
        .fields
        .iter()
        .map(|(total, earned)| {
            let cash = earned.map_or_else(|| "none".to_string(), |n| format!("some {n}"));
            format!("({total},{cash})")
        })
        .collect::<Vec<_>>();
    let [ff, fe, w] = view.totals;
    format!("⟨[{}],{ff},{fe},{w}⟩", values.join(","))
}

pub fn attempt(t: &Capture) -> String {
    let [mask, lo, hi, c, d, e, f, remaining, step, writes] = t.access;
    let scope = format!("⟨{mask},({lo},{hi}),({c},{d}),({e},{f}),{step}⟩");
    let status = t.fault.map_or_else(
        || "none".to_string(),
        |(code, i)| format!("some ({code},{i})"),
    );
    format!(
        "⟨{scope},{remaining},{writes},{},{},{:?},{},{status},{},{},{}⟩",
        t.before,
        t.version,
        t.inputs,
        events(&t.events),
        t.after,
        fields(&t.old),
        fields(&t.new)
    )
}
