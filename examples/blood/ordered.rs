use super::{selection::*, *};
use std::{hint::black_box, time::Instant};
use wtn_zyme::{
    Fault,
    floor::{Engine, Program, Trace, Transcript},
};

#[path = "../../perf/src/meter.rs"]
mod meter;
#[rustfmt::skip]
#[path = "../../tests/original/checkpoint.rs"]
#[allow(dead_code)]
mod original;
#[path = "../../tests/original/trace.rs"]
mod independent;
#[path = "origins.rs"]
mod origins;
#[path = "receipts.rs"]
pub(super) mod receipts;
#[path = "../../tests/original/floor.rs"]
mod reference;

fn proof_pin() -> Result<&'static str> {
    wtn_zyme::blood_scopes()
        .find(|g| g.0 == "floortrace")
        .map(|g| g.2)
        .ok_or_else(|| "trace_group".into())
}
const N: usize = 8192;
const ENGINES: [Engine; 3] = [Engine::Lowered, Engine::Folded, Engine::Consecutive];
const SMT: &[u8] = include_bytes!("../../proof/ledger/floor.smt2");
type Observation = std::result::Result<Transcript, Fault>;

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

enum Input<'a> {
    Trace,
    Portfolio(&'a Path),
    Retained(&'a Path),
}

fn checked(base: &Path, input: Input<'_>) -> Result<PathBuf> {
    let (scope, folder) = match input {
        Input::Trace => {
            let dir = base.join("coverage");
            fs::create_dir(&dir)?;
            ("floortrace", dir)
        }
        Input::Portfolio(dir) => ("all", dir.to_owned()),
        Input::Retained(dir) => {
            replay(base, dir, proof_pin()?)?;
            return Ok(dir.to_owned());
        }
    };
    let report = check(base, scope, &folder)?;
    let trace = report["rows"]
        .as_array()
        .ok_or("groups")?
        .iter()
        .find(|row| row[0] == "floortrace")
        .ok_or("trace_group")?;
    if trace[4] != proof_pin()? {
        return Err("trace_proof".into());
    }
    if scope == "all" {
        writeln!(
            fs::File::create_new(folder.join("verified.json"))?,
            "{report}"
        )?;
    }
    Ok(folder.join("floortrace"))
}

fn proof(base: &Path, input: Input<'_>) -> Result<Value> {
    let index = evidence::index(&checked(base, input)?, proof_pin()?)?;
    if index["sources"]
        != json!([
            [
                "proof/floortrace/Serial.lean",
                sha(include_bytes!("../../proof/floortrace/Serial.lean"))
            ],
            [
                "proof/floortrace/Program.lean",
                sha(include_bytes!("../../proof/floortrace/Program.lean"))
            ],
            [
                "proof/floortrace/Origins.lean",
                sha(include_bytes!("../../proof/floortrace/Origins.lean"))
            ]
        ])
    {
        return Err("trace_source".into());
    }
    let wtn = fs::read_to_string(base.join("wtn-revision"))?;
    let reference = wtn_zyme::Agent::preview_task(&json!("pq_succession"), &json!([0]))
        .map_err(|_| "reference")?;
    if reference[0]["preview"]["wtn"] != wtn.trim_end() {
        return Err("wtn_revision".into());
    }
    let original = base.join("reference");
    let mut source = vec![];
    for (name, expected) in [
        (
            "gates.rs",
            include_bytes!("../../tests/original/checkpoint.rs").as_slice(),
        ),
        (
            "floor_rule.rs",
            include_bytes!("../../tests/original/floor_rule.rs").as_slice(),
        ),
    ] {
        if fs::read(original.join(name))? != expected {
            return Err("wtn_reference".into());
        }
        source.push(json!([name, sha(expected)]));
    }
    let mut z3 = Command::new("z3")
        .args(["-T:8", "-in", "-smt2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let write = z3.stdin.take().ok_or("solver")?.write_all(SMT);
    let answer = z3.wait_with_output()?;
    write?;
    if !answer.status.success() || answer.stdout != b"unsat\nunsat\nsat\nsat\nsat\n" {
        return Err("trace_smt".into());
    }
    Ok(
        json!({"kernel":KERNEL,"index":proof_pin()?,"roots":roots(&index)?.len(),
        "smt":sha(SMT),"wtn":[wtn.trim_end(),source],"model":"locked_compare_and_validated_event_sequence",
        "compiler":[sha(include_bytes!("../../src/floor.rs")),sha(include_bytes!("../../src/floor/generated.rs")),
        sha(include_bytes!("../../src/checkpoint/folded.rs")),sha(include_bytes!("../../src/floor/program.rs")),
        sha(include_bytes!("../../src/origins.rs")),sha(include_bytes!("../../src/origins/rows.rs"))],
        "measurement":[sha(include_bytes!("../../tests/original/trace.rs")),sha(include_bytes!("ordered.rs")),
            sha(include_bytes!("selection.rs")),sha(include_bytes!("../../perf/src/meter.rs")),
            sha(include_bytes!("origins.rs")),sha(include_bytes!("../../tests/original/origins.rs"))]}),
    )
}

fn require_same(actual: &Observation, want: &Observation) -> Result<()> {
    if actual != want {
        return Err("trace_equivalence".into());
    }
    Ok(())
}

fn batch(trace: &Trace, arm: usize, out: &mut [Observation]) {
    if arm == 0 {
        for slot in out.iter_mut() {
            *slot = independent::execute(black_box(trace))
        }
    } else if arm == REUSE {
        let program = black_box(trace).program();
        for slot in out.iter_mut() {
            *slot = black_box(&program).replay(black_box(trace.initial()))
        }
    } else if arm == REBUILD {
        for slot in out.iter_mut() {
            let input = black_box(trace);
            *slot = input.program().replay(input.initial())
        }
    } else {
        let path = ENGINES[arm - 1];
        for slot in out.iter_mut() {
            *slot = black_box(trace).replay(path)
        }
    }
    black_box(out);
}

fn sample(
    trace: &Trace,
    arm: usize,
    out: &mut [Observation],
    expect: &Observation,
) -> Result<(u64, usize)> {
    out.fill(Err((31, usize::MAX)));
    let base = meter::reset();
    let clock = Instant::now();
    batch(trace, arm, out);
    let delta = clock.elapsed().as_nanos().try_into()?;
    let peak = meter::peak(base);
    if base != meter::reset() {
        return Err("trace_heap".into());
    }
    for event in out {
        require_same(event, expect)?
    }
    Ok((delta, peak))
}

fn measure(trace: &Trace, expected: Observation) -> Result<[Series; COUNT]> {
    let mut out = vec![Err((31, usize::MAX)); N];
    sample_series(|arm| sample(trace, arm, &mut out, &expected))
}

fn case(name: &str, input: Value, detail: bool) -> Result<Value> {
    let [initial, table, steps] = input.as_array().ok_or("trace")?.as_slice() else {
        return Err("trace".into());
    };
    let trace = Trace::parse(initial, table, steps).map_err(|_| "trace_shape")?;
    let expected = independent::execute(&trace);
    let Ok((_, _, lost)) = expected else {
        return Err("trace_transition".into());
    };
    let count = lost.map_or(trace.events().len(), |u| u[0] as usize + 1);
    let series = measure(&trace, expected)?;
    let (chosen, rows) = select(&series, detail)?;
    let mut got = [Err((31, usize::MAX))];
    batch(&trace, chosen, &mut got);
    require_same(&got[0], &expected)?;
    let result = trace
        .preview(got[0].map_err(|_| "trace_replay")?)
        .map_err(|_| "trace_output")?;
    if !detail {
        return Ok(json!({"v":1,"engine":ARMS[chosen],"proof":proof_pin()?,
            "p95_1000x":rows[chosen]["p95_1000x"],"memory_1000x":null,
            "holds":[rows[2]["hold"],rows[3]["hold"]],
            "lowered":rows[1]["hold"],"compiled":rows[REUSE]["hold"],"rebuild":rows[REBUILD]["hold"],
            "output":result,"dispatch":false,"promote":false,"authority":[]}));
    }
    let single = select(&series, false)?.0;
    Ok(
        json!({"case":name,"input":sha(&serde_json::to_vec(&input)?),
        "events":trace.events().len(),"consumed":count,"output":result,
        "equivalent":true,"executed":ARMS[chosen],"single":ARMS[single],"rows":rows}),
    )
}

fn workloads() -> Vec<(&'static str, Value)> {
    let chain: Vec<_> = (1u64..=64)
        .map(|i| [i + 1, i, i + 100, i + 200, i - 1, i + 99, i + 199])
        .collect();
    let table = json!([
        [2, 1, 101, 201, 0, 100, 200],
        [3, 2, 102, 202, 1, 101, 201],
        [3, 2, 103, 203, 1, 101, 201],
        [4, 3, 104, 204, 2, 102, 202]
    ]);
    let mut moves = vec![[0u64, 1, 0]];
    for i in 2..=64 {
        moves.push([2, i, 0])
    }
    let mut reads = vec![[1, 2, 0]; 64];
    reads[15] = [0, 1, 0];
    reads[31] = [2, 2, 0];
    reads[47] = [2, 3, 0];
    let mixed = json!([0, table, reads]);
    reads[47] = [2, 4, 1];
    let rival: Vec<_> = [
        [2, 2, 0],
        [2, 3, 0],
        [1, 2, 0],
        [1, 3, 0],
        [2, 4, 0],
        [1, 4, 0],
        [0, 1, 0],
        [1, 1, 0],
    ]
    .into_iter()
    .cycle()
    .take(64)
    .collect();
    vec![
        ("read", json!([2, table, vec![[1, 2, 0]; 64]])),
        ("advance", json!([0, chain, moves])),
        ("competing", json!([1, table, rival])),
        ("mixed", mixed),
        ("lost", json!([0, table, reads])),
    ]
}

pub(super) fn run(base: &Path, mode: &str, rest: &[String]) -> Result<Value> {
    if cfg!(debug_assertions) {
        return Err("trace_release".into());
    }
    let input = match (mode, rest) {
        ("one" | "suite", []) => Input::Trace,
        ("one", [path]) => Input::Retained(Path::new(path)),
        ("portfolio", [dir]) => Input::Portfolio(Path::new(dir)),
        _ => return Err("input".into()),
    };
    let data: Option<Value> = if mode == "one" {
        let mut bytes = Vec::new();
        io::stdin().take(16385).read_to_end(&mut bytes)?;
        if bytes.len() > 16384 {
            return Err("trace_limit".into());
        }
        Some(serde_json::from_slice(&bytes)?)
    } else {
        None
    };
    let evidence = proof(base, input)?;
    if let Some(v) = data {
        if v.get(0).is_some_and(|s| s == "pq_floor_match") {
            return origins::one(&v);
        }
        return case("input", v, false);
    }
    let receipts = if let ("portfolio", [path]) = (mode, rest) {
        receipts::suite(base, Some(&Path::new(path).join("readback")))?
    } else {
        Value::Null
    };
    let cases = workloads()
        .into_iter()
        .map(|(k, v)| case(k, v, true))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"v":1,"scope":"prepared_synthetic_traces","proof":evidence,"cases":cases,
        "replays_per_sample":N,"pairs":PAIRS,"blocks":BLOCKS,"limit_bp":300,
        "origins":origins::suite()?,
        "receipts":receipts,
        "compile_per_sample":{"compiled":1,"rebuild":N},
        "inline_B":{"trace":size_of::<Trace>(),"program":size_of::<Program>()},
        "platform":[env::consts::OS,env::consts::ARCH],"image":digest(&env::current_exe()?)?,
        "rss":null,"memory_1000x":null,"current":null,"retry":false,
        "promote":false,"dispatch":false,"authority":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_reject_stale_or_incomplete_replay() {
        for (name, input) in workloads() {
            let t = Trace::parse(&input[0], &input[1], &input[2]).unwrap();
            let expected = independent::execute(&t);
            for arm in 0..COUNT {
                let mut got = [Err((31, usize::MAX)); 2];
                batch(&t, arm, &mut got);
                for result in got {
                    require_same(&result, &expected).unwrap()
                }
            }
            let mut wrong = expected.unwrap();
            if name == "lost" {
                assert_eq!(wrong.2, Some([47, 2, 4]));
                wrong.2 = None
            } else {
                wrong.1 = None
            }
            assert!(require_same(&Ok(wrong), &expected).is_err());
            assert!(require_same(&Err((27, 0)), &expected).is_err());
        }
    }
}
