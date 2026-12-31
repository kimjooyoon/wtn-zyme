use super::{deciles, manifest, pins, probes, resume, run, thresholds};
use crate::{Graph, Result, Value, advance, gate, hash, json, plan, record, replay};
use std::{path::Path, process::Command};

const EIGHT: u64 = 8 << 20;
const TWO: u64 = 2 << 20;

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    gate::read(path.to_str().ok_or("review_path")?, limit)
}

fn json_file(path: &Path, limit: u64) -> Result<Value> {
    record::record(&read(path, limit)?)
}

fn table() -> Result<Value> {
    let raw = gate::read("ci/source.json", 4096)?;
    if raw != include_bytes!("../../../ci/source.json") {
        return Err("source_revision".into());
    }
    record::record(&raw)
}

pub(super) fn wtn_pin() -> Result<String> {
    let pins = table()?;
    let value = pins::wtn(&pins)?;
    let spec: Value = serde_json::from_str(include_str!("../../../ci/bulk.json"))?;
    if spec["original"]["source"] != value || spec["original"]["append"]["source"] != value {
        return Err("wtn_pin".into());
    }
    Ok(value.into())
}

fn verify_queries(graph: &Graph, plan: &Value, gate: &Value, attached: bool) -> Result<()> {
    if attached
        && let Some(ledger) = gate.get("ledger")
        && let Some(route) = ledger
            .as_array()
            .ok_or("ledger")?
            .iter()
            .find(|row| row[0] == "phase_patch" && row[1] == "route")
    {
        let page = graph
            .ask(&json!([
                "work",
                ["phase_rebind", 1, 0, "c1".repeat(32), 8192],
                1024
            ]))
            .ok_or("reviewed_rebind")?;
        let reply = &page[3][1];
        let selected = route[2]["selected"] == 134;
        if page[3][0] != ledger[0]
            || reply[2] != route[2]["decision"]
            || reply[3]["args"][1]
                != if selected {
                    "phase_read_patch"
                } else {
                    "phase_read_min"
                }
            || reply[4] != usize::from(!selected)
        {
            return Err("rebind_route".into());
        }
    }
    if attached
        && let Some(ledger) = gate.get("ledger")
        && let Some(route) = ledger
            .as_array()
            .ok_or("ledger")?
            .iter()
            .find(|row| row[0] == "phase_refresh" && row[1] == "route")
    {
        let task = if route[2]["selected"] == 139 {
            json!("phase_refresh")
        } else {
            route[2]["fallback"].clone()
        };
        for path in [json!([7, 0]), json!([7, 0, 4])] {
            let page = graph
                .ask(&json!([
                    "work",
                    ["phase_rebind", path, "c1".repeat(32), 8192],
                    1024
                ]))
                .ok_or("reviewed_refresh")?;
            let reply = &page[3][1];
            let call = &reply[3];
            if page[3][0] != ledger[0]
                || reply[0] != "phase_refresh"
                || reply[2] != route[2]["decision"]
                || call["call"] != "task"
                || call["args"][0] != "scoped"
                || call["args"][1] != task
                || call["args"][2][0] != json!({"2":path})
                || call["args"][3] != json!([[0, path]])
                || reply[4] != usize::from(task == "phase_read_min")
            {
                return Err("refresh_route".into());
            }
        }
    }
    let queries = probes::queries(gate, attached)?;
    let replies: Vec<Value> = queries
        .iter()
        .map(|q| graph.ask(q).ok_or("review_query"))
        .collect::<std::result::Result<_, _>>()?;
    for line in probes::verify(plan, gate, attached, &replies)? {
        eprintln!("{line}");
    }
    Ok(())
}

fn evaluate(args: &[String]) -> Result<Value> {
    let [source, program, run_id, attempt, digest, rest @ ..] = args else {
        return Err("review_args".into());
    };
    let source = gate::read(source, EIGHT)?;
    let program = gate::read(program, TWO)?;
    let run_id = run_id.parse()?;
    let attempt = attempt.parse()?;
    let mut graph = replay::decode(&source, digest)?;
    gate::exact(&graph, &program)?;
    let plan = record::record(&program)?;
    let eval = |extra| gate::evaluate(&source, &program, run_id, attempt, extra);
    let (gate, packed) = match rest {
        [] => (eval(None)?, None),
        [file] => (eval(Some(&gate::read(file, EIGHT)?))?, None),
        [op, file] if op == "10" => {
            let raw = gate::read(file, EIGHT)?;
            let (verdict, bytes) = gate::packed(&source, &program, run_id, attempt, &raw)?;
            (verdict, Some(bytes))
        }
        _ => return Err("review_args".into()),
    };
    eprintln!(
        "{}",
        json!([
            plan["counts"],
            plan["observed"],
            gate["states"],
            gate["progress"],
            gate["next"],
            gate["needed"],
            gate["stages"][0]["failed"]
        ])
    );
    thresholds::verify(&plan, &gate, digest)?;
    deciles::verify(&gate)?;
    verify_queries(&graph, &plan, &gate, false)?;
    gate::bind_review(&mut graph, &gate, &hash(format!("{gate}\n").as_bytes()))?;
    let pending = advance::pending(&graph, &gate)?;
    let checked = if gate["batch"]["action"] == "check" {
        pending.len()
    } else {
        0
    };
    eprintln!("{}", json!([gate["batch"], checked]));
    for k in gate["run_stages"].as_array().ok_or("review_steps")? {
        let index = k
            .as_u64()
            .and_then(|n| n.checked_div(10)?.checked_sub(1))
            .ok_or("step")?;
        let cut = gate["thresholds"].get(index as usize).ok_or("cut")?;
        eprintln!(
            "{}",
            json!(["checkpoint", k, cut, gate["done"], gate["domains_due"]])
        );
    }
    if run_id > 0 || gate["domains_due"] != json!([]) {
        verify_queries(&graph, &plan, &gate, true)?;
    }
    if let Some(bytes) = packed {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &bytes)?;
    }
    Ok(gate)
}

fn models() -> Result<Value> {
    let mut rows = Vec::new();
    for name in ["octets", "recheck", "usage", "crash", "spans", "race"] {
        let file = format!("proof/ledger/{name}.smt2");
        let bytes = gate::read(&file, TWO)?;
        if matches!(name, "octets" | "recheck" | "usage") {
            let out = run(Command::new("z3").args(["-T:8", "-in", "-smt2"]), &bytes)?;
            if !out.status.success() || !out.stderr.is_empty() || out.stdout != b"unsat\n" {
                return Err(format!("proof/{name}").into());
            }
        }
        rows.push(json!([file, hash(&bytes)]));
    }
    Ok(Value::Array(rows))
}

fn approved(dir: &Path) -> Result<(Value, Value, Value, Vec<String>)> {
    let source = read(&dir.join("62.json"), EIGHT)?;
    let program = read(&dir.join("plan.json"), TWO)?;
    let raw = read(&dir.join("gate.json"), TWO)?;
    let receipt = record::record(&raw)?;
    let evidence = if receipt.get("observations").is_some() {
        Some(read(&dir.join("plan-observations.json"), EIGHT)?)
    } else {
        None
    };
    let gate = gate::evaluate(
        &source,
        &program,
        receipt["run"].as_u64().ok_or("review_run")?,
        receipt["attempt"].as_u64().ok_or("review_attempt")?,
        evidence.as_deref(),
    )?;
    if gate != receipt || gate["qualified"] != true || gate["rejected"] != json!({}) {
        return Err("review_receipt".into());
    }
    let mut graph = replay::decode(&source, gate["graph"].as_str().ok_or("review_graph")?)?;
    gate::exact(&graph, &program)?;
    gate::bind_review(&mut graph, &gate, &hash(&raw))?;
    let mut ids = advance::pending(&graph, &gate)?;
    if gate["batch"]["action"] != "check" {
        ids.clear();
    }
    drop(graph);
    Ok((
        serde_json::from_slice(&source)?,
        serde_json::from_slice(&program)?,
        gate,
        ids,
    ))
}

fn checkpoint(bin: &Path, dir: &Path) -> Result<Value> {
    let (graph, plan, gate, ids) = approved(dir)?;
    let bin = bin.canonicalize()?;
    let restart = resume::verify(&bin)?;
    manifest::create(&bin, &graph, &plan, &gate, &ids, &restart, &models()?)
}

fn fixtures(bin: &Path, mode: &str, dir: &Path) -> Result<Value> {
    let gate = json_file(&dir.join("gate.json"), TWO)?;
    let graph = replay::load(
        &dir.join("62.json"),
        gate["graph"].as_str().ok_or("fixture_graph")?,
    )?;
    let receipt = plan::fixtures::execute(&graph)?;
    let path = "ci/fixtures.json";
    if mode == "emit" {
        advance::coverage(&receipt["suite"], &receipt, &gate)?;
        let result = run(
            Command::new(bin).args(["20", "emit", path]),
            format!("{}\n", receipt["suite"]).as_bytes(),
        )?;
        if !result.status.success() || !result.stderr.is_empty() {
            return Err("fixture_emit".into());
        }
    }
    let suite = json_file(Path::new(path), 65536)?;
    advance::coverage(&suite, &receipt, &gate)?;
    Ok(receipt)
}

pub(super) fn entry(bin: &Path, op: &str, args: &[String]) -> Result<bool> {
    let reply = match (op, args) {
        ("60", _) => evaluate(args)?,
        ("61", [dir]) => checkpoint(bin, Path::new(dir))?,
        ("62", []) => {
            print!("{}", pins::list(&table()?)?);
            return Ok(true);
        }
        ("62", [slug]) if slug == "wtn" => {
            println!("{}", wtn_pin()?);
            return Ok(true);
        }
        ("62", [path, head]) => {
            let graph = json_file(Path::new(path), EIGHT)?;
            pins::check(&table()?, &graph, head)?
        }
        ("63", [path]) => {
            deciles::verify(&json_file(Path::new(path), TWO)?)?;
            return Ok(true);
        }
        ("64", []) => resume::verify(&bin.canonicalize()?)?,
        ("65", [mode, dir]) if matches!(mode.as_str(), "run" | "emit") => {
            fixtures(bin, mode, Path::new(dir))?
        }
        ("66", [path, extra @ ..]) if extra.len() <= 1 => {
            let mut result = json_file(Path::new(path), TWO)?;
            if let [other] = extra {
                let append = json_file(Path::new(other), TWO)?;
                if !result.is_object()
                    || result.get("append").is_some()
                    || result["source"] != append["source"]
                    || ["retry", "dispatch", "promote"]
                        .iter()
                        .any(|field| append[*field] != false)
                {
                    return Err("original_append".into());
                }
                result["append"] = append;
            }
            let spec = json_file(Path::new("ci/bulk.json"), TWO)?;
            if result.is_null() || result != spec["original"] {
                return Err("original".into());
            }
            result
        }
        _ => return Err("review_args".into()),
    };
    println!("{reply}");
    Ok(true)
}
