use super::{
    Case, Command, PAIRS, Path, Result, Row, Value, check, choice, delta, hash, json, launch,
    program,
};
use std::{fs, time::Instant};
mod compile;
pub(crate) mod projection;
mod session;
pub(crate) mod window;
pub(in crate::native) use compile::emit;
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/group.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/preview_group.smt2",
    include_bytes!("../../../../../proof/ledger/preview_group.smt2"),
);
const DESIGN: &str = "9afbb77e6017a985005b206fdc0175fdaa3f101efa27bbc3b7fdbbdd2aa7cfa9";

fn family(spec: &Value) -> Option<&str> {
    Some(
        spec[0]
            .as_str()?
            .strip_prefix("wtn-zyme#")?
            .split_once('.')?
            .0,
    )
}

fn envelope(reply: &[u8]) -> Result<Vec<u8>> {
    let mut v = b"[64,118,[".to_vec();
    for (i, r) in reply
        .strip_suffix(b"\n")
        .ok_or("group_newline")?
        .split(|&c| c == 10)
        .enumerate()
    {
        check(r.starts_with(b"[71,") && r.ends_with(b"]"), "group_oracle")?;
        if i > 0 {
            v.push(b',');
        }
        v.extend_from_slice(r);
    }
    v.extend_from_slice(b"]]\n");
    Ok(v)
}

struct Experiment<'a> {
    meter: &'a Path,
    heap: &'a Path,
    root: &'a Path,
}

impl Experiment<'_> {
    fn sample(&self, mode: &str, bytes: &[u8], want: &[u8]) -> Result<[u64; 2]> {
        let mut cmd = Command::new(self.heap);
        cmd.arg(mode);
        let r = launch::capture(cmd, self.root, bytes, 512)?;
        check(r.status.success() && r.stderr.is_empty(), "group_heap_exit")?;
        let (input, (reply, peak, held)): (String, (String, u64, u64)) =
            serde_json::from_slice(&r.stdout)?;
        check(
            input == hash(bytes) && reply == hash(want),
            "group_heap_hash",
        )?;
        Ok([peak, held])
    }
    fn pairs(&self, arms: [&[Vec<u8>; 2]; 2], repeat: usize) -> Result<(Vec<Row>, Vec<[u64; 2]>)> {
        let mut pairs = Vec::with_capacity(PAIRS);
        let mut retained = Vec::with_capacity(PAIRS);
        for i in 0..PAIRS {
            let mut order = if i % 4 < 2 { [0, 2, 1] } else { [2, 0, 1] };
            if i % 2 == 1 {
                order.reverse();
            }
            let mut costs = [[0; 2]; 3];
            for a in order {
                let [bytes, want] = arms[a.min(1)];
                let mut cmd = Command::new(self.meter);
                cmd.arg(if a == 2 { "7" } else { "5" })
                    .arg(repeat.to_string());
                let r = launch::isolated(cmd, self.root, bytes, want.len())?;
                check(r.stdout == *want && !r.costs.contains(&0), "group_result")?;
                costs[a] = r.costs;
            }
            let [[a, b], [c, d], prior] = costs;
            pairs.push([i as u64, (i % 2) as u64, a, b, c, d]);
            retained.push(prior);
        }
        Ok((pairs, retained))
    }
    fn run(&self, cases: &[Case]) -> Result<(Value, Value)> {
        let name = family(&cases[0].spec).ok_or("group_name")?;
        check(
            cases.iter().all(|c| family(&c.spec) == Some(name)),
            "group_order",
        )?;
        let source = compile::source(cases);
        let n = source.iter().filter(|&&c| c == 10).count();
        let start = Instant::now();
        let old = compile::build(&source, n, false)?;
        let base_ns = u64::try_from(start.elapsed().as_nanos())?;
        let [short, answer] = &old;
        check(
            short
                .iter()
                .eq(cases.iter().flat_map(|c| &c.prepared.input[1]))
                && answer.iter().eq(cases.iter().flat_map(|c| &c.answer)),
            "group_shortest",
        )?;
        let sizes = [n, source.len(), short.len(), answer.len()];
        let hashes = [hash(&source), hash(short), hash(answer)];
        if n > 16 || source.len() > 1 << 20 || answer.len() + 11 > 262145 {
            return Ok((
                json!([[name, sizes, hashes, null, 0], null, null, [base_ns, null]]),
                Value::Null,
            ));
        }
        let start = Instant::now();
        let new = compile::build(&source, n, true)?;
        let joined_ns = u64::try_from(start.elapsed().as_nanos())?;
        let [frame, reply] = &new;
        check(*reply == envelope(answer)?, "group_equivalence")?;
        let repeat = (128usize << 10)
            .div_ceil(short.len() + answer.len())
            .clamp(2, 128);
        let spec = json!([
            name,
            sizes,
            hashes,
            [frame.len(), reply.len(), hash(frame), hash(reply)],
            repeat
        ]);
        let peak = [
            self.sample("118", short, answer)?,
            self.sample("window", frame, reply)?,
        ];
        let prior = self.sample("retained", frame, reply)?;
        let (rows, retained) = self.pairs([&old, &new], repeat)?;
        Ok((
            json!([spec, peak, delta::encode(&rows)?, [base_ns, joined_ns]]),
            json!([name, prior, retained]),
        ))
    }
}

fn seal(entries: &[Value]) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.preview_group.1",
        super::lookup::RESIDENT,
        entries.iter().map(|e| &e[0]).collect::<Vec<_>>(),
    ))?))
}

pub(super) fn collect(cases: &[Case], meter: &Path) -> Result<[Value; 2]> {
    check(cases.len() == 90, "group_cases")?;
    let bin = super::super::path("ZYME_HEAP")?;
    let before = hash(&fs::read(&bin)?);
    let dir = launch::fresh(b"")?;
    let profiler = Experiment {
        meter,
        heap: &bin,
        root: &dir.0,
    };
    let mut entries = vec![];
    let mut windows = vec![];
    for chunk in cases.as_chunks::<10>().0 {
        let (entry, window) = profiler
            .run(chunk)
            .map_err(|e| format!("group/{}/{e}", chunk[0].spec[0]))?;
        entries.push(entry);
        windows.push(window);
    }
    launch::image(&dir.0, b"")?;
    check(before == hash(&fs::read(&bin)?), "group_heap_changed")?;
    let digest = seal(&entries)?;
    check(digest == DESIGN, "group_design")?;
    Ok([
        json!([hash(PROOF.1), digest, entries, before]),
        json!([hash(window::PROOF.1), digest, windows]),
    ])
}

pub(in crate::native) fn probe(bin: &Path, include_window: bool) -> Result<Value> {
    let [groups, windows] = collect(
        &program::build(bin)?.cases,
        &super::super::path("ZYME_METER")?,
    )?;
    Ok(if include_window {
        Value::Array(vec![groups, windows])
    } else {
        groups
    })
}

fn decide(spec: &Value, heap: &Value, series: &Value) -> Result<(bool, Value)> {
    let [n, _, a, b]: [usize; 4] = serde_json::from_value(spec[1].clone())?;
    let Some(bytes) = spec[3][0].as_u64() else {
        check(
            spec[3].is_null() && heap.is_null() && series.is_null() && spec[4] == 0,
            "group_hold",
        )?;
        return Ok((false, json!({"reasons":["capacity"]})));
    };
    let rows = delta::decode(series)?;
    check(delta::encode(&rows)? == *series, "group_canonical")?;
    let mut m = choice::assess(&rows).ok_or("group_pairs")?;
    let [[peak, held], [new_peak, new_held]]: [[usize; 2]; 2] =
        serde_json::from_value(heap.clone())?;
    check(
        (2..=16).contains(&n)
            && b >= n
            && spec[3][1] == b + 11
            && held >= b - n
            && new_held >= b + 10
            && held <= peak
            && new_held <= new_peak
            && peak <= 1 << 30
            && new_peak <= 1 << 30,
        "group_heap",
    )?;
    let reasons = m["reasons"].as_array_mut().ok_or("group_reasons")?;
    for (fail, name) in [
        (bytes >= a as u64, "wire"),
        (new_peak > peak, "heap_peak"),
        (new_held > held, "heap_held"),
    ] {
        if fail {
            reasons.push(json!(name));
        }
    }
    let selected = reasons.is_empty();
    Ok((selected, m))
}

pub(super) fn pages(v: &Value) -> Result<Vec<Value>> {
    let [proof, digest, groups, heap] = v[11].as_array().ok_or("group_data")?.as_slice() else {
        return Err("group_shape".into());
    };
    let entries = groups.as_array().ok_or("group_list")?;
    check(
        *proof == hash(PROOF.1)
            && *heap == v[5][0]
            && entries.len() == 9
            && digest == DESIGN
            && seal(entries)? == DESIGN,
        "group_design",
    )?;
    let mut out = vec![Value::Null];
    let (mut offered, mut used) = (0, 0);
    let mut window = window::Report::open(v)?;
    for (i, e) in entries.iter().enumerate() {
        let [s, h, d, ns] = e.as_array().ok_or("group_entry")?.as_slice() else {
            return Err("group_record".into());
        };
        let name = s[0].as_str().ok_or("group_id")?;
        check(
            (i * 10..i * 10 + 10).all(|j| family(&v[2][j][0]) == Some(name)),
            "group_binding",
        )?;
        let [t0, t1]: [Option<u64>; 2] = serde_json::from_value(ns.clone())?;
        check(
            t0.is_some_and(|x| x > 0)
                && if s[3].is_null() {
                    t1.is_none()
                } else {
                    t1.is_some_and(|x| x > 0)
                },
            "group_cost",
        )?;
        let (mut use_new, mut m) = decide(s, h, d)?;
        if let Some(report) = &mut window {
            let eligible = report.observe(i, s, h, d)?;
            if use_new && !eligible {
                use_new = false;
                m["reasons"] = json!(["window"]);
            }
        }
        let mut sizes = s[1].clone();
        let mut hashes = s[2].clone();
        if use_new {
            used += 1;
            for k in 0..2 {
                sizes[k + 2] = s[3][k].clone();
                hashes[k + 1] = s[3][k + 2].clone();
            }
        }
        let subject = format!("preview_group/{}", hash(&serde_json::to_vec(s)?));
        out.push(json!([
            "preview_group",
            name,
            if use_new { 118 } else { 0 },
            sizes,
            hashes,
            subject
        ]));
        let mut stats =
            json!({"calls":s[1][0],"separate_B":s[1],"compile_ns":ns,"reasons":m["reasons"]});
        if !d.is_null() {
            offered += 1;
            stats["joined_B"] = json!([s[3][0], s[3][1]]);
            stats["heap"] = h.clone();
            stats["repeat"] = s[4].clone();
            stats["pairs"] = json!(["pairs", "preview_group", name, 0]);
            out.push(json!([
                "preview_group",
                name,
                "resident_block",
                m["baseline"],
                m["candidate"],
                m["ratio_milli"]
            ]));
        }
        out.push(json!(["preview_group", name, "costs", stats]));
    }
    out[0] = json!(["preview_group","summary",{"families":entries.len(),"eligible":used,"measured":offered,
        "pairs":offered*PAIRS,"arms":["shortest_71_106_109",118],"WTN_timed":false,
        "compile":"single_ns_excluded","heap":["peak","held"],"block":["ns","RSS_B"],
        "fields":["min","p50","p95","p99","max","spread_bp"],"limit_bp":choice::LIMIT_BP,
        "promote":false,"dispatch":false,"authority":[],"emit":[13,88],"next":["work",["preview_group","family"]]}]);
    if let Some(report) = window {
        out.extend(report.finish());
    }
    if let Some(data) = v.get(13) {
        out.extend(projection::pages(data, entries)?);
    }
    Ok(out)
}
