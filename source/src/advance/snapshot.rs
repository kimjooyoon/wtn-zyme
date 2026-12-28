use super::{Bytes, Result, Run, Value, archive, get, hash, json, remote, replay_files, require};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

fn value(files: &Bytes, name: &str) -> Result<Value> {
    crate::record::record(get(files, name)?)
}
fn max(name: &str) -> Option<usize> {
    match name {
        "21.json" | "bridge-build.json" | "claim-build.json" | "22.jsonl" => Some(16384),
        "55.json" | "56.json" | "reconnect.json" | "paired.json" | "cycle.json" | "prefix.json"
        | "fold.json" | "period.json" | "bundle.json" | "retained.json" | "stream.json" => {
            Some(1 << 20)
        }
        _ => archive::limit(name),
    }
}
fn load(run: &Run, list: &Value, index: u8) -> Result<(Value, Bytes)> {
    let item = archive::choose(run, list, index)?;
    archive::fetch(item, |raw| archive::unpack_with(raw, max))
}
fn arr(v: &Value) -> Result<&[Value]> {
    Ok(v.as_array().ok_or("expected array")?)
}
fn proof(s: &str) -> Result<String> {
    Ok(hash(match s {
        "Recovery" => include_bytes!("../../../proof/ledger/Recovery.smt2").as_slice(),
        "Payout" => include_bytes!("../../../proof/ledger/Payout.smt2").as_slice(),
        "Fence" => include_bytes!("../../../proof/ledger/Fence.smt2").as_slice(),
        "Visibility" => include_bytes!("../../../proof/ledger/Visibility.smt2").as_slice(),
        _ => return Err("proof".into()),
    }))
}
fn reconnect(f: &Bytes, a: &Value, src: &Value) -> Result<Value> {
    let x = value(f, "reconnect.json")?;
    let s = value(f, "55.json")?;
    let bind: Value = serde_json::from_slice(include_bytes!("../../../ci/supply.json"))?;
    require(
        s["peer"] == bind
            && x["v"] == 1
            && x["synthetic"] == true
            && x["dispatch"] == false
            && x["retry"] == false
            && x["wtn"] == s["selected"]["binary"][1]
            && x["wtn"] == s["inputs"]["binary"],
        "reference",
    )?;
    let mut counts = [0usize; 3];
    let mut fence = [0usize; 4];
    for c in x["decisions"]["trace"].as_str().ok_or("trace")?.bytes() {
        *counts
            .get_mut(c.wrapping_sub(b'0') as usize)
            .ok_or("selection")? += 1;
    }
    for versions in arr(&x["fences"])? {
        for t in arr(versions)? {
            fence[0] += arr(&t[1])?.len();
            fence[1] += arr(&t[2])?.len();
            for group in arr(&t[3])? {
                for q in arr(group)? {
                    let i = match q[0].as_u64() {
                        Some(1) => 2,
                        Some(0) => 3,
                        _ => return Err("read".into()),
                    };
                    fence[i] += 1;
                }
            }
        }
    }
    let tr = x["visibility"]["trace"].as_str().ok_or("visibility")?;
    let n = arr(&x["visibility"]["pages"])?.len();
    require(
        n == 10 && tr.len() == 160 && tr.bytes().all(|c| c == b'0' || c == b'1'),
        "visibility",
    )?;
    let mut v = json!({"v":x["v"],"wtn":x["wtn"],"proof":proof("Recovery")?,"graph":[750,751,752,753],"cases":x["cases"],
        "synthetic":x["synthetic"],"dispatch":x["dispatch"],"retry":x["retry"],"scope":"read_selection",
        "shape":x["decisions"]["shape"],"counts":counts,"route":["hold","receipts","earnings"],
        "source":src,"artifact":a,"reference":bind["selected"]["source"][1],"host":value(f,"21.json")?});
    v["payout"] = json!({"proof":proof("Payout")?,"graph":[761,762,763],"scope":"observed_payouts",
        "columns":["paid","unique","gross_fee_net_free_earned","source_B","summary_B"],"views":x["views"],"authority":[],"promote":false});
    v["fence"] = json!({"proof":proof("Fence")?,"graph":[768,769,770],"scope":"checked_receipt_and_two_replays",
        "diagnostics":fence[0],"confirmations":fence[1],"reads":fence[2],"held":fence[3],"retry":false,"authority":[],"promote":false});
    v["visibility"] = json!({"proof":proof("Visibility")?,"graph":(780..790).collect::<Vec<_>>(),"scope":"retained_text_visibility",
        "pages":n*3,"slots":n*9,"decisions":tr.len(),"reads":tr.matches('1').count(),"writes":0,"dispatch":false,"authority":[],"promote":false});
    Ok(v)
}

fn save(root: &Path, name: &str, data: &[u8]) -> Result<()> {
    let mode = if name == "wtn-zyme-source" {
        0o500
    } else {
        0o400
    };
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(root.join(name))?
        .write_all(data)?;
    Ok(())
}

pub(super) fn entry(sha: &str, id: u64, dest: &str) -> Result<bool> {
    let d = Path::new(dest);
    require(
        !d.try_exists()? && sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) && id > 0,
        "snapshot_args",
    )?;
    let run = Run::exact(0, sha, id)?;
    require(run.state == "success" && remote::refs()?[0] == sha, "main")?;
    let list = remote::json_api(&format!("runs/{}/artifacts", run.id))?;
    let (a, f) = load(&run, &list, 0)?;
    let mut primary = replay_files(&run, a.clone(), &f, &remote::files(sha)?)?;
    let (b, v) = load(&run, &list, 2)?;
    let src = run.source();
    let c = value(&f, "checkpoint.json")?;
    let g = value(&f, "gate.json")?;
    let p = value(&f, "plan.json")?;
    let mut report = json!({"v":1,"source":src,"artifacts":[a,b],"binding":c["source"],"execution":c["execution"],
     "peer":serde_json::from_slice::<Value>(include_bytes!("../../../ci/peers.json"))?[0],"host":value(&v,"21.json")?,
     "authority":[],"promote":false,"fixtures":value(&f,"fixtures.json")?,"reconnect":reconnect(&f,&a,&src)?});
    for k in [
        "paired", "fold", "cycle", "period", "prefix", "retained", "bundle", "stream",
    ] {
        report[k] = value(&v, &format!("{k}.json"))?;
    }
    for k in ["bundle", "stream"] {
        report[k]["gate"] = value(&f, &format!("{k}-gate.json"))?;
    }
    if primary.graph.data.nodes.contains("wtn-zyme#claim_build")
        || f.contains_key("claim-build.json")
        || f.contains_key("bridge-build.json")
    {
        let data = value(&f, "claim-build.json")?;
        let supply = value(&f, "55.json")?;
        let delivery = value(&f, "56.json")?;
        let measurements = value(&f, "plan-observations.json")?;
        let costs = get(&f, "22.jsonl")?
            .split_inclusive(|b| *b == b'\n')
            .map(crate::record::record)
            .collect::<Result<Vec<_>>>()?;
        let mut times = costs.iter().filter(|v| v[0] == 1095);
        let cost = times.next().ok_or("claim_time")?;
        require(
            times.next().is_none()
                && data[0] == value(&f, "bridge-build.json")?
                && data[0][7] == measurements["ledger"]["raw"]["bins"][1]
                && supply["binary"][1] == delivery["binary"][0]
                && supply["selected"]["binary"][0] == delivery["binary"][1]
                && supply["selected"]["binary"][1] == supply["claims"]["binary"][0][1]
                && supply["claims"]["binary"][1][1] == data[3][7],
            "adapter_bind",
        )?;
        report["claim_build"] = json!([
            data,
            supply["references"],
            cost,
            [
                supply["binary"][0],
                supply["binary"][1],
                supply["selected"]["binary"][0],
                supply["selected"]["binary"][1]
            ]
        ]);
    }
    let body = format!("{report}\n").into_bytes();
    require(body.len() <= 65536, "report_budget")?;
    crate::report::attach(&mut primary.graph, &g, &body, &hash(&body))?;
    let latest = Run::exact(0, sha, id)?;
    require(
        latest.state == "success"
            && latest.source() == run.source()
            && latest.repo == run.repo
            && remote::refs()?[0] == sha,
        "stale_head",
    )?;
    let mut data = Bytes::new();
    for k in [
        "62.json",
        "plan.json",
        "gate.json",
        "plan-observations.json",
    ] {
        data.insert(k.into(), get(&f, k)?.to_owned());
    }
    data.insert("report.json".into(), body);
    data.insert("wtn-zyme-source".into(), fs::read(env::current_exe()?)?);
    let sums: BTreeMap<_, _> = data.iter().map(|(k, v)| (k.clone(), hash(v))).collect();
    let tool = |op: usize| {
        json!([
            "./wtn-zyme-source",
            op,
            "62.json",
            sums["62.json"],
            ".",
            sums["gate.json"],
            sums["report.json"]
        ])
    };
    let runtime = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        _ => return Err("host".into()),
    };
    let receipt = json!({"v":1,"source":src,"artifact":a,"authority":[],"contract":report["fixtures"]["suite"]["contract"],
        "runtime":runtime,"counts":p["counts"],"hashes":sums,"mcp":tool(17),"query":tool(5)});
    fs::DirBuilder::new().mode(0o700).create(d)?;
    for (name, data) in data {
        save(d, &name, &data)?;
    }
    save(d, "receipt.json", format!("{receipt}\n").as_bytes())?;
    println!(
        "{}",
        json!([
            src,
            a,
            b,
            c["linked"],
            g["batch"],
            p["counts"],
            report["fixtures"]["suite"]["cases"]
        ])
    );
    Ok(true)
}
