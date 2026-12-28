use super::*;
use crate::native::duel::path;
use wtn_zyme::Agent;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/wire.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_wire.smt2",
    include_bytes!("../../../../../proof/ledger/phase_wire.smt2"),
);
pub(in crate::native::duel) const CASES: [&str; 4] = ["train", "holdout", "repeat", "fragmented"];
const ARMS: [&str; 2] = ["phase_wire", "phase_reuse"];

struct Trial {
    request: Vec<u8>,
    fingerprint: Value,
    record: Value,
}

fn trial(i: usize) -> Result<Trial> {
    let (p, record, _, request) = pack::infer(i)?;
    let mut a = Agent::open(None).map_err(|_| "wire_agent")?;
    let run = |a: &mut Agent, q: &Value| a.request(q).map_err(|_| "wire_request");
    let ans = run(&mut a, &request)?;
    let encoded = serde_json::to_vec(&request)?;
    let reply = serde_json::to_vec(&ans)?;
    let frame = hex::encode(&p.frame);
    check(
        ans[4] == p.tag
            && ans[5] == frame
            && record[2] == hash(&encoded)
            && record[3] == hash(&p.frame),
        "wire_source",
    )?;
    let r = run(&mut a, &json!([64, 124, p.tag, frame, 16384]))?;
    check(
        r[5] == false && r[2][3] == request[2] && r[2][0] == request[3] && r[4].is_array(),
        "wire_residual",
    )?;
    let mut compact = request.clone();
    compact[4] = r[4].clone();
    check(run(&mut a, &compact)? == ans, "wire_same")?;
    let reduced = serde_json::to_vec(&compact)?;
    let specialized = wtn_zyme::book::phase::rebind(
        &reply,
        request[2].as_str().ok_or("wire_pin")?,
        u8::try_from(request[3].as_u64().ok_or("wire_mask")?)?,
        request[5].as_u64().ok_or("wire_cap")?,
    )
    .map_err(|_| "wire_specialize")?;
    check(specialized == reduced, "wire_native")?;
    let next = hash(&reply);
    let mut other = compact;
    other[2] = json!(next);
    let rebound = run(&mut a, &other)?;
    check(
        rebound[4] != p.tag
            && rebound[2] == ans[2]
            && a.request(&json!([64, 124, p.tag, rebound[5], 0])).is_err(),
        "wire_binding",
    )?;
    let fingerprint = json!([
        hash(&encoded),
        next,
        hash(&reduced),
        encoded.len(),
        reply.len(),
        reduced.len()
    ]);
    Ok(Trial {
        request: encoded,
        fingerprint,
        record,
    })
}

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("../../../../examples/zyme-heap/wire.rs")),
        hash(include_bytes!(
            "../../../../../src/book/phase/pack/stream.rs"
        )),
        hash(include_bytes!("../../../../../src/book/phase/residual.rs"))
    ])
}

fn input(packed: &Value) -> Result<Vec<u8>> {
    let mut input = Vec::new();
    for i in 0..CASES.len() {
        let t = trial(i)?;
        check(packed[1][i][0] == t.record, "wire_case")?;
        input.extend_from_slice(&t.request);
        input.push(10);
    }
    Ok(input)
}

pub(in crate::native::duel) fn collect(heap: &Path, packed: &Value) -> Result<Value> {
    let input = input(packed)?;
    let bin = hash(&std::fs::read(heap)?);
    let root = launch::fresh(b"")?;
    let mut cmd = Command::new(heap);
    cmd.arg("112");
    let raw = launch::capture(cmd, &root.0, &input, 65536)?;
    check(
        raw.status.success() && raw.stderr.is_empty() && bin == hash(&std::fs::read(heap)?),
        "wire_meter",
    )?;
    launch::image(&root.0, b"")?;
    let rows = crate::record::record(&raw.stdout)?;
    Ok(json!([header(), bin, rows]))
}

fn prep(samples: &Value) -> Result<[[u64; 6]; 2]> {
    let pairs: Vec<[u64; 2]> = serde_json::from_value(samples.clone())?;
    check(pairs.len() == PAIRS, "wire_prep_size")?;
    let rows: Vec<Row> = pairs
        .iter()
        .enumerate()
        .map(|(i, &[ns, b])| [i as u64, (i % 2) as u64, ns, b, ns, b])
        .collect();
    let result = choice::assess(&rows).ok_or("wire_prep")?;
    Ok(serde_json::from_value(result["baseline"].clone())?)
}

fn threshold(low: u64, high: u64, setup: u64) -> Option<u64> {
    setup.checked_div(low.checked_sub(high)?)?.checked_add(1)
}

fn report(
    key: &str,
    part: &str,
    arm: usize,
    case: usize,
    entry: &Value,
    out: &mut Vec<Value>,
) -> Result<()> {
    let rows: Vec<Row> = serde_json::from_value(entry[arm].clone())?;
    check(rows.len() == PAIRS, "wire_count")?;
    let m = choice::assess(&rows).ok_or("wire_pairs")?;
    let mut eligible = m["eligible"] == true;
    let mut least = Some(1);
    if arm == 2 {
        let h = prep(&entry[3])?;
        let low = rows.iter().map(|r| r[2]).min().ok_or("wire_low")?;
        let high = rows.iter().map(|r| r[4]).max().ok_or("wire_high")?;
        least = threshold(low, high, h[0][4]);
        let safe = h[0][5] <= choice::LIMIT_BP
            && h[1][5] <= choice::LIMIT_BP
            && h[1][4] <= rows.iter().map(|r| r[3]).min().ok_or("wire_heap")?;
        eligible &= safe && least.is_some() && entry[0][5].as_u64() < entry[0][3].as_u64();
        out.push(json!([
            key,
            part,
            "setup",
            h,
            least,
            safe,
            format!("/ledger/raw/phase/6/2/{case}/3")
        ]));
    }
    out.push(json!([
        key,
        part,
        "wire_B",
        entry[0][3],
        entry[0][4],
        entry[0][5],
        entry[0][0],
        entry[0][1],
        entry[0][2]
    ]));
    for k in 0..2 {
        out.push(json!([
            key,
            part,
            (["elapsed_ns", "peak_heap_B"][k]),
            m["baseline"][k],
            m["candidate"][k],
            m["ratio_milli"][k]
        ]));
    }
    out.push(json!([
        key,
        part,
        "pairs",
        format!("/ledger/raw/phase/6/2/{case}/{arm}"),
        m["reasons"],
        eligible,
        if eligible { least } else { None }
    ]));
    Ok(())
}

pub(super) fn replay(raw: &Value, bin: &Value, packed: &Value) -> Result<Vec<Value>> {
    let [id, meter, entries] = raw.as_array().ok_or("wire_receipt")?.as_slice() else {
        return Err("wire_receipt_size".into());
    };
    check(
        *id == header() && meter == bin && crate::record::digest(bin),
        "wire_meter_hash",
    )?;
    let entries = entries
        .as_array()
        .filter(|a| a.len() == CASES.len())
        .ok_or("wire_entries")?;
    let mut out = Vec::new();
    for (key, pair) in ARMS.into_iter().zip([
        ["json_value", "typed_stream"],
        ["typed_stream", "residual_124"],
    ]) {
        out.push(json!([
            key,
            "scope",
            pair,
            "release_resident",
            "request_bytes_to_response_bytes",
            "allocator_peak_excludes_input",
            PAIRS,
            WARM,
            choice::LIMIT_BP,
            PROOF.0,
            id[0],
            bin
        ]));
        out.push(json!([
            key,
            "fields",
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "floor_milli",
            ["request", "reply", "residual_request"],
            "extra_calls_strict_win",
            "no_dispatch"
        ]));
    }
    for (i, e) in entries.iter().enumerate() {
        let t = trial(i)?;
        check(
            e.as_array().is_some_and(|a| a.len() == 4)
                && e[0] == t.fingerprint
                && packed[1][i][0] == t.record,
            "wire_identity",
        )?;
        for (n, key) in ARMS.into_iter().enumerate() {
            report(key, CASES[i], n + 1, i, e, &mut out)?;
        }
        for j in 0..PAIRS {
            check(
                e[1][j][4] == e[2][j][2] && e[1][j][5] == e[2][j][3],
                "wire_shared",
            )?;
        }
    }
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let mut packed = json!([hash(pack::PROOF.1), []]);
    for i in 0..CASES.len() {
        packed[1]
            .as_array_mut()
            .ok_or("wire_meta")?
            .push(json!([trial(i)?.record]));
    }
    let raw = collect(&path("ZYME_HEAP")?, &packed)?;
    Ok(
        json!({"pages":replay(&raw,&raw[1],&packed)?,"raw":raw,"dispatch":false,"retry":false,"authority":[],"promote":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_is_charged_and_ties_do_not_select() {
        assert_eq!(threshold(50, 20, 30), Some(2));
        assert_eq!(threshold(50, 20, 29), Some(1));
        assert_eq!(threshold(50, 50, 1), None);
        assert_eq!(threshold(50, 70, 1), None);
        assert_eq!(threshold(51, 50, u64::MAX), None);
    }
    #[test]
    fn selector_compiler_requires_matching_program_work_and_samples() -> Result<()> {
        let mut entries = vec![];
        let mut cases = vec![];
        for i in 0..CASES.len() {
            let t = trial(i)?;
            cases.push(json!([t.record]));
            let first: Vec<_> = (0..PAIRS).map(|n| [n, n % 2, 1000, 500, 200, 50]).collect();
            let reuse: Vec<_> = (0..PAIRS).map(|n| [n, n % 2, 200, 50, 100, 30]).collect();
            entries.push(json!([t.fingerprint, first, reuse, vec![[200, 40]; PAIRS]]));
        }
        let packed = json!([hash(pack::PROOF.1), cases]);
        let bin = json!(hash(b"meter"));
        let raw = json!([header(), bin, entries]);
        let pages = replay(&raw, &bin, &packed)?;
        check(
            pages
                .iter()
                .any(|r| r[0] == ARMS[1] && r[2] == "pairs" && r[6] == 3),
            "wire_test",
        )?;
        for key in ["/0/1", "/1", "/2/0/0/2", "/2/1/1/7/1", "/2/3/3/2/1"] {
            let mut bad = raw.clone();
            *bad.pointer_mut(key).unwrap() = Value::Null;
            assert!(replay(&bad, &bin, &packed).is_err());
        }
        let mut bad = raw.clone();
        bad[2][1][2][4][2] = json!(201);
        assert!(replay(&bad, &bin, &packed).is_err());
        let mut noisy = raw.clone();
        noisy[2][0][3][3][0] = json!(350);
        noisy[2][1][3][3][1] = json!(101);
        for r in replay(&noisy, &bin, &packed)? {
            if r[0] == ARMS[1] && r[2] == "pairs" && (r[1] == "train" || r[1] == "holdout") {
                assert!(r[6].is_null() && r[5] == false);
            }
        }
        Ok(())
    }
}
