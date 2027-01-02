use crate::{R, Value, json};

pub(crate) const PREVIEW_PREFIX: [(u16, u8); 6] =
    [(865, 2), (869, 2), (882, 1), (900, 1), (904, 1), (924, 2)];

pub(crate) struct Step {
    pub id: u16,
    pub key: &'static str,
    pub name: &'static str,
    pub fields: &'static [&'static str],
    pub tags: &'static str,
    pub out: &'static str,
    pub after: Option<u16>,
}

pub(crate) struct Family {
    pub base: u16,
    pub steps: &'static [Step],
    pub src: &'static str,
    pub test: &'static str,
    pub model: Option<&'static str>,
    run: fn(&str, &[&Value]) -> R<Value>,
}

macro_rules! family {
    ($base:literal,$name:ident,$proof:expr) => {
        Family {
            base: $base,
            steps: crate::$name::STEPS,
            src: concat!("src/", stringify!($name), ".rs"),
            test: concat!("tests/capabilities/", stringify!($name), ".rs"),
            model: $proof,
            run: crate::$name::run,
        }
    };
}

pub(crate) const FAMILIES: &[Family] = &[
    family!(800, octets, Some("proof/ledger/octets.smt2")),
    family!(820, recheck, Some("proof/ledger/recheck.smt2")),
    family!(840, usage, Some("proof/ledger/usage.smt2")),
    family!(860, resume, Some("proof/ledger/resume.smt2")),
    family!(880, crash, Some("proof/ledger/crash.smt2")),
    family!(900, findex, None),
    family!(920, fdelta, None),
    family!(940, dindex, None),
    family!(960, isolate, Some("proof/ledger/epochs.smt2")),
    family!(980, covplan, None),
    family!(1000, settle, None),
    family!(1020, payers, None),
    family!(1040, fundguard, None),
    family!(1060, coalesce, None),
    family!(1080, casplan, None),
    family!(1100, fair, None),
    family!(1120, gatereview, None),
    family!(1140, refine, None),
    family!(1160, proofplan, None),
    family!(1180, spans, Some("proof/ledger/spans.smt2")),
    family!(2160, award, None),
    family!(2220, checkpoint, Some("proof/ledger/checkpoint.smt2")),
    family!(2250, cutover, None),
    family!(2270, floor, Some("proof/ledger/floor.smt2")),
    family!(2320, blood, Some("ci/blood/Roots.lean")),
    family!(2370, origins, Some("proof/floortrace/Origins.lean")),
    family!(2400, readback, Some("proof/readback/Status.lean")),
    family!(2500, credit, Some("proof/credit/Frozen.lean")),
];

fn steps() -> impl Iterator<Item = &'static Step> {
    FAMILIES.iter().flat_map(|f| f.steps)
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    steps().map(|s| {
        let n = s.fields.len();
        let mut expr = vec![json!(s.name)];
        expr.extend((0..n).map(|k| json!({"1":[k]})));
        json!([s.name,s.fields,[1,n,[expr],[{"0":[0]}]]])
    })
}

pub(crate) fn describe(key: &str) -> Option<[Value; 2]> {
    let s = steps().find(|s| s.key == key)?;
    Some([
        json!({"call":"task","args":["run",s.name,s.fields],"out":s.out,"authority":"none","dispatch":false,"retry":false}),
        json!({"scope":"preview","issuer":"host","effects":[]}),
    ])
}

pub(crate) fn envelope(preview: &Value) -> Value {
    json!({"preview":preview,"authority":"none","dispatch":false})
}

impl Family {
    pub(crate) fn eval(&self, step: &Step, params: &[&Value]) -> R<Value> {
        self.preview(step, params).map(|data| envelope(&data))
    }

    pub(crate) fn preview(&self, step: &Step, params: &[&Value]) -> R<Value> {
        if params.len() != step.fields.len() {
            return Err((27, 0));
        }
        (self.run)(step.name, params)
    }
}

pub(crate) fn execute(op: &Value, params: &[&Value]) -> Option<R<Value>> {
    let name = op.as_str()?;
    for f in FAMILIES {
        if let Some(step) = f.steps.iter().find(|s| s.name == name) {
            return Some(f.eval(step, params));
        }
    }
    None
}
