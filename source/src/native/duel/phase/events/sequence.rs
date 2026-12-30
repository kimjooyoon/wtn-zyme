use super::*;
use std::time::Instant;
use wtn_zyme::{
    Agent,
    book::{
        effects::forecast::RECORD_BYTES,
        fused::history::{join, sequence::Sequence},
    },
};

pub(in crate::native::duel) mod order;
mod replies;

const BASE: &[u8] = b"deposit p 200\noffer c7 p 50\n";
const EDIT: &[u8] = b"deposit p 30\nday\n";
const REQUEST: &[u8] = b"phase_counts c0 c1 c2 c3 c4 c5 c6 c7 c8\n";
const WIDTH: usize = 48;

struct Unit {
    args: Vec<String>,
    input: Vec<u8>,
}

fn consume(out: launch::Output) -> Result<Vec<u8>> {
    check(out.status.success() && out.stderr.is_empty(), "series_exit")?;
    Ok(out.stdout)
}

fn forecast(bin: &Path, dir: &Path, tasks: &[Unit], expected: &[u8]) -> Result<[u64; 2]> {
    let mut ns = 0u64;
    let mut peak = 0;
    let mut rest = expected;
    for t in tasks {
        let mut cmd = Command::new(bin);
        cmd.args(&t.args);
        let (head, tail) = if tasks.len() == 1 {
            (rest, &[][..])
        } else {
            rest.split_at(RECORD_BYTES)
        };
        let out = launch::capture(cmd, dir, &t.input, head.len())?;
        ns = ns.checked_add(out.costs[0]).ok_or("series_ns")?;
        peak = peak.max(out.costs[1]);
        check(consume(out)? == head, "series_record")?;
        rest = tail;
    }
    check(rest.is_empty(), "series_count")?;
    Ok([ns, peak])
}

pub(in crate::native) fn measure(word: &str, op: &str) -> Result<Value> {
    let recover = op != "152";
    let n = join::count(word).map_err(|_| "series_domain")?;
    let wt = path("WTN")?;
    let zy = path("ZYME_BRIDGE")?;
    let binary = |bin: &Path| -> Result<String> { Ok(hash(&std::fs::read(bin)?)) };
    let (original, image) = (binary(&wt)?, binary(&zy)?);
    let mut agent = Agent::open(None).map_err(|_| "series_init")?;
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let key = agent
        .request(&json!([45, src]))
        .map_err(|_| "series_source")?[1]
        .clone();
    let anchor = hash(EDIT);
    let mut data = BASE.to_vec();
    let mut split = Vec::with_capacity(n);
    let mut stream = vec![];
    let mut records = Vec::with_capacity(n * RECORD_BYTES);
    let mut ack_bytes = vec![];
    let mut compile = [0u64; 2];
    let dir = launch::fresh(BASE)?;
    let query = REQUEST.repeat(WIDTH);
    for _ in 0..n {
        let start = data.len();
        let before = hash(&data);
        let q = json!([64, 131, before, key, src, [30], [[0, 9, 0, WIDTH]], 0]);
        let clock = Instant::now();
        let compiled = agent.prepare_commit(&q).map_err(|_| "series_prepare")?;
        let seal = compiled.header()[1][3]
            .as_str()
            .ok_or("series_seal")?
            .to_owned();
        let code = compiled
            .release(&corpus::digest(&seal)?, 262144)
            .map_err(|_| "series_program")?;
        let args = vec![
            "151".into(),
            start.to_string(),
            "131".into(),
            before,
            seal.clone(),
            anchor.clone(),
            "131074".into(),
            "2".into(),
            EDIT.len().to_string(),
            "1".into(),
            "0".into(),
            "8".into(),
            (WIDTH * 9).to_string(),
            (WIDTH * 384).to_string(),
        ];
        split.push(Unit {
            args,
            input: if recover {
                code
            } else {
                [data.as_slice(), &code].concat()
            },
        });
        compile[0] += clock.elapsed().as_nanos() as u64;
        let clock = Instant::now();
        let mut input = agent
            .request(&json!([64, 129, start, anchor, q, 262144]))
            .map_err(|_| "series_input")?;
        let frame = hex::decode(input[3][4].as_str().ok_or("series_frame")?)?;
        input[3][4] = Value::Null;
        serde_json::to_writer(&mut stream, &input)?;
        stream.push(10);
        stream.extend(frame);
        compile[1] += clock.elapsed().as_nanos() as u64;
        let ack = consume(launch::run(&wt, 0, &dir.0, EDIT, 1024)?)?;
        check(ack == b"{\"added\":2}\n", "series_ack")?;
        data.extend(EDIT);
        launch::image(&dir.0, &data)?;
        let view = consume(launch::run(&wt, 1, &dir.0, &query, WIDTH * 384)?)?;
        check(
            view.iter().filter(|&&x| x == 10).count() == WIDTH,
            "series_view",
        )?;
        let reply = [ack, view].concat();
        records.extend([151, 1, 131]);
        for h in [&image, &seal, &hash(&data)] {
            records.extend(hex::decode(h)?);
        }
        records.extend(u32::try_from(reply.len())?.to_le_bytes());
        records.extend(hex::decode(hash(&reply))?);
        ack_bytes.extend(reply);
    }
    launch::image(&dir.0, &data)?;
    let clock = Instant::now();
    let plan = join::Program::read(n, &stream[..])
        .and_then(|s| s.quote(262144))
        .map_err(|_| "series_join")?;
    let grant = plan[2][2].as_str().ok_or("series_key")?;
    let raw = hex::decode(plan[2][4].as_str().ok_or("series_plan")?)?;
    let size = data.len().to_string();
    let input = [data.as_slice(), &raw].concat();
    let q = Sequence::read(word, grant, &size, &input[..])
        .and_then(|s| s.quote())
        .map_err(|_| "series_static")?;
    check(
        q == json!([
            64,
            152,
            n,
            grant,
            hash(&data),
            data.len(),
            131074,
            2 * n,
            9,
            0,
            8,
            n * 9 * WIDTH,
            n * RECORD_BYTES,
            false
        ]),
        "series_scope",
    )?;
    let args = vec![
        "152".into(),
        word.into(),
        grant.into(),
        hash(&data),
        size,
        ack_bytes.len().to_string(),
        "131074".into(),
        (2 * n).to_string(),
        "9".into(),
        "0".into(),
        "8".into(),
        (n * 9 * WIDTH).to_string(),
    ];
    let combined = [Unit { args, input }];
    compile[1] += clock.elapsed().as_nanos() as u64;
    let isolated = launch::fresh(&[])?;
    let oracle = json!([
        "wtn.add+snapshot",
        original,
        hash(&data),
        n * WIDTH,
        ack_bytes.len(),
        hash(&ack_bytes)
    ]);
    let pins = json!([image, grant, hash(&raw), hash(&records)]);
    if recover {
        let verified = forecast(&zy, &isolated.0, &combined, &records)?;
        launch::image(&isolated.0, &[])?;
        let trial = replies::Trial {
            wt: &wt,
            zy: &zy,
            data: &data,
            steps: &split,
            expected: &ack_bytes,
            records: &records,
            grant,
            frame: &raw,
            query: &query,
        };
        let ordered = (op == "154")
            .then(|| order::Run::new(&combined[0], &records, compile[1], verified))
            .transpose()?;
        let result = trial.measure(oracle, pins, compile[0], ordered)?;
        check(
            binary(&wt)? == original && binary(&zy)? == image,
            "series_image",
        )?;
        return Ok(result);
    }
    let mut rows = vec![];
    for j in 0..WARM + PAIRS {
        let order = (j + WARM) % 2;
        let run = |tasks: &[Unit]| forecast(&zy, &isolated.0, tasks, &records);
        let [a, b] = if order == 0 {
            [run(&split)?, run(&combined)?]
        } else {
            let b = run(&combined)?;
            [run(&split)?, b]
        };
        if j >= WARM {
            rows.push([(j - WARM) as u64, order as u64, a[0], a[1], b[0], b[1]]);
        }
    }
    launch::image(&isolated.0, &[])?;
    check(
        binary(&wt)? == original && binary(&zy)? == image,
        "series_image",
    )?;
    let wire = |units: &[Unit]| units.iter().map(|u| u.input.len()).sum::<usize>();
    report(
        n,
        oracle,
        pins,
        [wire(&split), wire(&combined)],
        compile,
        rows,
    )
}

fn report(
    n: usize,
    oracle: Value,
    pins: Value,
    wire: [usize; 2],
    compile: [u64; 2],
    rows: Vec<[u64; 6]>,
) -> Result<Value> {
    let stats = choice::assess(&rows).ok_or("series_assess")?;
    Ok(json!({
        "schema":1,"task":"wtn-zyme#forecast_chain","op":131,"n":n,"oracle":oracle,"pins":pins,
        "work":["same_prepared_prediction_records",151,152,"sum_elapsed_ns","max_child_peak_B"],
        "calls":[n,1],"stdin_B":wire,"out_B":n*RECORD_BYTES,
        "prepare_ns":compile,"warm":WARM,"measure":stats,"samples":rows,
        "dispatch":false,"promote":false,"retry":false,"authority":[]
    }))
}

struct Evidence {
    rows: Vec<[u64; 6]>,
    wire: [usize; 2],
    oracle: Value,
    pins: Value,
}

fn evidence_for(v: &Value, n: usize, bins: &Value) -> Result<Evidence> {
    let rows: Vec<[u64; 6]> = serde_json::from_value(v["samples"].clone())?;
    let wire: [usize; 2] = serde_json::from_value(v["stdin_B"].clone())?;
    let o = &v["oracle"];
    let p = &v["pins"];
    check(
        rows.len() == PAIRS
            && !wire.contains(&0)
            && o.as_array().is_some_and(|a| a.len() == 6)
            && o[0] == "wtn.add+snapshot"
            && o[3] == n * WIDTH
            && o[4].as_u64().is_some_and(|k| (1..=4194304).contains(&k))
            && [&o[1], &o[2], &o[5]].into_iter().all(crate::record::digest)
            && p.as_array()
                .is_some_and(|a| a.len() == 4 && a.iter().all(crate::record::digest))
            && *bins == json!([o[1], p[0]])
            && o[1] != p[0],
        "series_scope",
    )?;
    Ok(Evidence {
        rows,
        wire,
        oracle: o.clone(),
        pins: p.clone(),
    })
}

fn validate(v: &Value, n: usize, bins: &Value, basis: &Value) -> Result<()> {
    let Evidence {
        rows,
        wire,
        oracle,
        pins,
    } = evidence_for(v, n, bins)?;
    let compile: [u64; 2] = serde_json::from_value(v["prepare_ns"].clone())?;
    let mut expected = report(n, oracle, pins, wire, compile, rows)?;
    expected["basis"] = basis.clone();
    check(v == &expected, "series_compare")
}

#[test]
fn series_rechecks_costs_and_cannot_delegate_authority() {
    let a = hash(b"wtn");
    let b = hash(b"host");
    let pins = json!([b, b, b, b]);
    let oracle = json!(["wtn.add+snapshot", a, a, WIDTH, 100, a]);
    let basis = json!([1, 2, 3]);
    let bins = json!([a, b]);
    let rows = (0..PAIRS as u64)
        .map(|i| [i, i % 2, 900, 800, 100, 800])
        .collect();
    let mut v = report(1, oracle, pins, [100, 80], [1, 2], rows).unwrap();
    v["basis"] = basis.clone();
    let check = |v: &Value| validate(v, 1, &bins, &basis);
    check(&v).unwrap();
    assert!(validate(&v, 1, &json!([b, a]), &basis).is_err());
    assert!(validate(&v, 2, &bins, &basis).is_err());
    for field in ["promote", "retry", "dispatch", "unsupported"] {
        let mut bad = v.clone();
        bad[field] = true.into();
        assert!(check(&bad).is_err());
    }
    for (key, i, j) in [("samples", 0, 4), ("samples", 1, 1)] {
        let mut bad = v.clone();
        bad[key][i][j] = 7000.into();
        assert!(check(&bad).is_err());
    }
    v["basis"][0] = 0.into();
    assert!(check(&v).is_err());
}

pub(in crate::native::duel) fn attached(
    word: &str,
    ledger: &Value,
    evidence: &[String],
    op: &str,
) -> Result<Value> {
    let n = join::count(word).map_err(|_| "series_domain")?;
    let bound = json!([
        ledger["binding"],
        ledger["platform"],
        hash(&serde_json::to_vec(ledger)?)
    ]);
    let v = match evidence {
        [] => {
            let mut v = measure(word, op)?;
            if op == "154" {
                v["control"]["basis"] = bound.clone();
            }
            v["basis"] = bound.clone();
            v
        }
        [file, pin] => {
            let raw = crate::gate::read(file, 16384)?;
            check(hash(&raw) == *pin, "series_pin")?;
            crate::record::record(&raw)?
        }
        _ => return Err("series_args".into()),
    };
    let verify = match op {
        "154" => order::validate,
        "153" => replies::validate,
        _ => validate,
    };
    verify(&v, n, &ledger["raw"]["bins"], &bound)?;
    if evidence.is_empty() {
        return Ok(v);
    }
    Ok(json!([
        op.parse::<u8>()?,
        n,
        v["measure"]["eligible"],
        v["measure"]["ratio_milli"],
        v["measure"]["reasons"],
        false
    ]))
}
