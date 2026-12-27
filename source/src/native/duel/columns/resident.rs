use super::{
    Case, Command, PAIRS, Path, Result, Row, Value, check, choice, hash, json, launch, program,
};
use wtn_zyme::Agent;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/resident.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/indexed.smt2",
    include_bytes!("../../../../../proof/ledger/indexed.smt2"),
);
pub(super) const POSITIONS: &str =
    "ab1dc0a1213b497962ba714a13a95db79e5b6178f21c1cba991ea2463b477600";
const DESIGN: &str = "3402baa9d9ee19ca581b6f85a227a3b8746243e9afdfc6ea08ef1100617e8af7";

#[derive(Default)]
pub(super) struct Prepared {
    pub(super) input: [Vec<u8>; 2],
    choices: [usize; 3],
}

impl Prepared {
    pub(super) fn push(
        &mut self,
        rows: &Value,
        plain: &[u8],
        compact: &[u8],
        want: &[u8],
    ) -> Result<()> {
        let old = if compact.len() < plain.len() {
            compact
        } else {
            plain
        };
        let plan = Agent::pack_indexed(rows, usize::MAX).map_err(|_| "resident_compile")?;
        let index = Agent::indexed_frame(rows);
        let packed = index.as_ref().ok().map(serde_json::to_vec).transpose()?;
        let best = if let Some(frame) = &packed {
            check(
                Agent::stream_columns(frame).as_deref() == Some(want),
                "resident_decision",
            )?;
            if frame.len() < old.len() {
                frame.as_slice()
            } else {
                old
            }
        } else {
            old
        };
        check(
            plan[2][2] == plain.len()
                && plan[2][3] == compact.len()
                && plan[2][4] == json!(packed.as_ref().map(Vec::len))
                && plan[4] == false
                && serde_json::to_vec(&plan[3])? == best,
            "resident_budget",
        )?;
        self.choices[if best == plain {
            0
        } else if best == compact {
            1
        } else {
            2
        }] += 1;
        for (buf, bytes) in self.input.iter_mut().zip([old, best]) {
            buf.extend_from_slice(bytes);
            buf.push(10);
        }
        Ok(())
    }

    fn spec(&self, case: &Case) -> Value {
        let [a, b] = &self.input;
        let repeat = (128usize << 10)
            .div_ceil(a.len() + case.answer.len())
            .clamp(2, 256);
        json!([
            case.spec[0],
            case.spec[2],
            self.choices,
            [a.len(), b.len(), case.answer.len()],
            [hash(a), hash(b), case.spec[6][2]],
            repeat
        ])
    }
}

fn design<'a>(base: &str, specs: impl Iterator<Item = &'a Value>) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.resident.1",
        base,
        hash(PROOF.1),
        specs.collect::<Vec<_>>(),
    ))?))
}

pub(super) fn prepare(cases: &[Case]) -> Result<(String, Vec<Value>)> {
    derive(cases, super::lookup::DESIGN)
}
pub(super) fn derive(cases: &[Case], base: &str) -> Result<(String, Vec<Value>)> {
    let specs: Vec<_> = cases.iter().map(|c| c.prepared.spec(c)).collect();
    Ok((design(base, specs.iter())?, specs))
}

fn pairs(meter: &Path, dir: &Path, c: &Case, spec: &Value, n: usize) -> Result<Vec<Row>> {
    let mut rows = Vec::with_capacity(n);
    let repeat = spec[5].as_u64().ok_or("resident_repeats")?.to_string();
    for i in 0..n {
        let first = i % 2;
        let mut arms = [[0; 2]; 2];
        for a in [first, 1 - first] {
            let mut cmd = Command::new(meter);
            cmd.args(["5", &repeat]);
            let record = launch::isolated(cmd, dir, &c.prepared.input[a], c.answer.len())?;
            check(
                record.stdout == c.answer && !record.costs.contains(&0),
                "resident_output",
            )?;
            arms[a] = record.costs;
        }
        let [[a, b], [x, y]] = arms;
        rows.push([i as u64, first as u64, a, b, x, y]);
    }
    Ok(rows)
}

fn selected(s: &Value, base: &Value) -> bool {
    base[3][1] != 0 && s[2][2] != 0
}

fn measure(
    cases: &[Case],
    specs: &[Value],
    meter: &Path,
    n: usize,
    code: Option<u16>,
) -> Result<Value> {
    let root = launch::fresh(b"")?;
    let mut out = vec![];
    for (i, (c, s)) in cases.iter().zip(specs).enumerate() {
        if selected(s, &c.spec) && code.is_none_or(|id| s[1] == id) {
            let rows =
                pairs(meter, &root.0, c, s, n).map_err(|e| format!("resident/{}/{e}", s[0]))?;
            out.push((i, rows));
        }
    }
    launch::image(&root.0, b"")?;
    check(!out.is_empty(), "resident_empty")?;
    Ok(json!(out))
}

pub(super) fn pages(
    data: &Value,
    base: &[Value],
    features: (bool, bool, bool),
) -> Result<Vec<Value>> {
    let [proof, specs, measured] = data.as_array().ok_or("resident_data")?.as_slice() else {
        return Err("resident_header".into());
    };
    let specs = specs.as_array().ok_or("resident_specs")?;
    check(
        proof == &hash(PROOF.1)
            && design(
                if features.2 {
                    super::lookup::DESIGN
                } else if features.1 {
                    super::restart::DESIGN
                } else if features.0 {
                    super::BINDING_DESIGN
                } else {
                    super::ACCESS_DESIGN
                },
                specs.iter(),
            )? == if features.2 {
                super::lookup::RESIDENT
            } else if features.1 {
                super::restart::RESIDENT
            } else if features.0 {
                POSITIONS
            } else {
                DESIGN
            }
            && specs.len() == base.len(),
        "resident_design",
    )?;
    let mut samples = measured
        .as_array()
        .ok_or("resident_measured")?
        .iter()
        .enumerate();
    let mut out = vec![Value::Null];
    let mut bytes = vec![
        [0u64; 2];
        if features.2 {
            6
        } else if features.1 {
            4
        } else {
            2
        }
    ];
    let mut scored = 0;
    let mut eligible = 0;
    let mut shorter = 0;
    let mut replays = 0;
    for (s, c) in specs.iter().zip(base) {
        let original = &c[0];
        check(
            s[0] == original[0] && s[1] == original[2] && s[4][2] == original[6][2],
            "resident_identity",
        )?;
        let bound = original[3][1] != 0;
        let key = format!("resident/{}", hash(&serde_json::to_vec(s)?));
        let (points, path) = if selected(s, original) {
            let (i, entry) = samples.next().ok_or("resident_missing")?;
            let pos = entry[0].as_u64().ok_or("resident_index")? as usize;
            check(specs.get(pos) == Some(s), "resident_subject")?;
            let p = choice::assess(&super::points(entry)?).ok_or("resident_sample")?;
            scored += 1;
            eligible += usize::from(p["eligible"] == true);
            replays += s[5].as_u64().ok_or("resident_repeat")? * (2 * PAIRS as u64);
            (p, json!(format!("/ledger/raw/columns/4/2/{i}/1")))
        } else {
            (Value::Null, Value::Null)
        };
        let [a, b, _]: [u64; 3] = serde_json::from_value(s[3].clone())?;
        shorter += usize::from(b < a);
        let class = super::restart::source(s[0].as_str().ok_or("resident_topic")?, bound);
        let scope = super::restart::SOURCES[class];
        let sum = bytes.get_mut(class).ok_or("resident_class")?;
        sum[0] += a;
        sum[1] += b;
        out.push(json!(["resident",s[0],s,points,path,key,scope,{"dispatch":false,"authority":[],"promote":false}]));
    }
    check(samples.next().is_none(), "resident_extra")?;
    out[0] = json!(["resident","summary",{
        "steps":specs.len(),"shorter":shorter,"bytes":bytes,"scope":&super::restart::SOURCES[..bytes.len()],
        "paired":scored,"pairs":scored*PAIRS,"timed_passes":replays,"eligible":eligible,
        "method":"warm_decode_eval_encode_compare","clock":"elapsed_ns_per_block",
        "peak":"wait4_child_B_including_warmup","warmup":1,"arms":[[71,106],[71,106,109]],
        "pick":"min_input_B_per_page","measured":if features.1{"reference_and_changed_input"}else{"wtn_replay_and_changed_input"},
        "WTN_timed":false,"compiler_timed":false,"io_timed":false,"dispatch":false,"promote":false,
        "next":["work",["resident","id"]],"spec":["id","step","counts_71_106_109","bytes","sha256","repeats"]
    }]);
    Ok(out)
}

pub(super) fn collect(cases: &[Case], meter: &Path) -> Result<Value> {
    let (digest, specs) = prepare(cases)?;
    check(digest == super::lookup::RESIDENT, "resident_design")?;
    let measured = measure(cases, &specs, meter, PAIRS, None)?;
    Ok(json!([hash(PROOF.1), specs, measured]))
}

#[test]
fn timing_requires_both_host_evidence_and_a_changed_frame() {
    for bound in [false, true] {
        for changed in [false, true] {
            let base = json!([null, null, null, [1, usize::from(bound)]]);
            let spec = json!([null, null, [0, 0, usize::from(changed)]]);
            assert_eq!(selected(&spec, &base), bound && changed);
        }
    }
}

#[test]
fn prior_receipts_cannot_supply_a_missing_resident_benchmark() {
    let mut graph = json!({"files":{}});
    let mut proof = json!({"raw":{"columns":[null,null,null,{}]}});
    graph["files"][super::ACCESS_FILE] = json!(1);
    assert!(super::version(&graph, &proof).is_ok());
    graph["files"][FILE] = json!(1);
    assert!(super::version(&graph, &proof).is_err());
    proof["raw"]["columns"]
        .as_array_mut()
        .unwrap()
        .push(json!([]));
    assert!(super::version(&graph, &proof).is_ok());
    assert!(pages(&proof["raw"]["columns"][4], &[], (false, false, false)).is_err());
    graph["files"].as_object_mut().unwrap().remove(FILE);
    assert!(super::version(&graph, &proof).is_err());
}

pub(in crate::native) fn probe(bin: &Path, args: &[String]) -> Result<Value> {
    let cases = program::build(bin)?.cases;
    let (digest, specs) = prepare(&cases)?;
    let mut data = json!({"digest":digest,"proof":hash(PROOF.1),"dispatch":false,"promote":false,"authority":[]});
    match args {
        [] => {}
        [mode] => {
            let code = mode.parse::<u16>()?;
            let n = if code == 1 { 1 } else { PAIRS };
            data["series"] = measure(
                &cases,
                &specs,
                &super::super::path("ZYME_METER")?,
                n,
                (code != 1).then_some(code),
            )?;
        }
        _ => return Err("resident_args".into()),
    }
    data["specs"] = specs.into();
    Ok(data)
}
