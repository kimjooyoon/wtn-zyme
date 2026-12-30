use super::*;
use wtn_zyme::book::fused::history::reconcile::observe;

pub(in crate::native::duel) const OBSERVE: &str =
    "wtn-zyme/src/book/fused/history/reconcile/observe.rs";

pub(super) struct Monitor {
    expected: observe::Expected,
    report: Value,
}

fn summary(n: usize, pins: &Value, oracle: &Value) -> Value {
    let end = &oracle[4];
    json!([64, 155, pins[3], 0, n, end, end, end, null, false])
}

impl Monitor {
    pub(super) fn read(n: usize, mut records: &[u8], pins: &Value, oracle: &Value) -> Result<Self> {
        let expected = observe::Expected::read(
            n,
            digest(&pins[3])?,
            digest(&pins[0])?,
            digest(&oracle[2])?,
            &mut records,
        )
        .map_err(|_| "observe_forecast")?;
        check(records.is_empty(), "observe_records")?;
        Ok(Self {
            expected,
            report: summary(n, pins, oracle),
        })
    }

    pub(super) fn begin(&self) -> observe::Probe<'_> {
        self.expected.begin()
    }

    pub(super) fn confirm(&self, probe: observe::Probe<'_>) -> Result<Value> {
        let observed = probe.finish().map_err(|_| "observe_end")?;
        check(observed == self.report, "observe_match")?;
        Ok(observed)
    }
}

fn evidence(report: Value, n: usize) -> Result<Value> {
    let size = serde_json::to_vec(&report)?.len() + 1;
    check(size <= observe::MAX_REPORT, "observe_context")?;
    Ok(json!({
        "tool":155,"arms":["wtn",131,154],"samples_per_arm":PAIRS,
        "records_B":n*RECORD_BYTES,"reply_B":report[7],"report_B":size,"report":report,
        "scope":"supplied_bytes","child_time_includes_check":false,
        "settled":null,"authority":[],"retry":false
    }))
}

pub(super) struct Run<'a> {
    unit: &'a Unit,
    observed: Option<Value>,
    tag: String,
    delta: String,
    prep: [u64; 4],
    rows: Vec<[u64; 2]>,
}

impl<'a> Run<'a> {
    pub(super) fn new(
        unit: &'a Unit,
        records: &[u8],
        compiled: u64,
        forecast: [u64; 2],
    ) -> Result<Self> {
        let start = Instant::now();
        let [_, n, key, _, bytes, ..] = unit.args.as_slice() else {
            return Err("order_args".into());
        };
        let q = Sequence::read(n, key, bytes, &unit.input[..])
            .and_then(|seq| seq.order_quote(&hash(records)))
            .map_err(|_| "order_quote")?;
        let tag = q[2].as_str().ok_or("order_tag")?.to_owned();
        let count = join::count(n).map_err(|_| "order_domain")?;
        let delta = hash(&EDIT.repeat(count));
        check(
            q == json!([
                64,
                154,
                tag,
                delta,
                hash(BASE),
                BASE.len(),
                EDIT.len() * count,
                count,
                false
            ]),
            "order_shape",
        )?;
        let quote = u64::try_from(start.elapsed().as_nanos())?;
        Ok(Self {
            unit,
            observed: None,
            tag,
            delta,
            prep: [compiled, forecast[0], forecast[1], quote],
            rows: Vec::with_capacity(PAIRS),
        })
    }

    pub(super) fn sample(&mut self, t: &replies::Trial<'_>, i: usize) -> Result<()> {
        let dir = launch::fresh(BASE)?;
        let call = |tag: &str| {
            let mut cmd = Command::new(t.zy);
            cmd.arg("154")
                .arg(&dir.0)
                .arg(tag)
                .arg(&self.delta)
                .args(&self.unit.args[1..]);
            cmd
        };
        let refused =
            |tag: &str| launch::capture(call(tag), &dir.0, &self.unit.input, t.expected.len());
        if i == 0 {
            let out = refused(t.grant)?;
            check(
                out.stdout.is_empty()
                    && out.status.code() == Some(1)
                    && out.stderr == b"[-1,18,0]\n",
                "order_read_grant",
            )?;
            launch::image(&dir.0, BASE)?;
        }
        let out = t
            .meter
            .capture(call(&self.tag), &dir.0, &self.unit.input, t.expected.len())?;
        let costs = out.costs;
        let actual = consume(out)?;
        let mut probe = t.monitor.begin();
        probe.push(&actual).map_err(|_| "observe_order")?;
        self.observed = Some(t.monitor.confirm(probe)?);
        check(actual == t.expected, "order_reply")?;
        launch::image(&dir.0, t.data)?;
        if i == 0 {
            let out = refused(&self.tag)?;
            check(
                out.stdout.is_empty()
                    && out.status.code() == Some(1)
                    && out.stderr == b"[-1,19,0]\n",
                "order_stale",
            )?;
            launch::image(&dir.0, t.data)?;
        }
        if i >= WARM {
            self.rows.push(costs)
        }
        Ok(())
    }

    pub(super) fn finish(self, control: Value) -> Result<Value> {
        let mut v = report(control, self.prep, self.unit.input.len(), self.rows)?;
        let n = v["n"].as_u64().ok_or("order_count")? as usize;
        v["observation"] = evidence(self.observed.ok_or("order_unobserved")?, n)?;
        check(v["tag"] == self.tag, "order_binding")?;
        Ok(v)
    }
}

fn digest(v: &Value) -> Result<[u8; 32]> {
    let mut d = [0; 32];
    hex::decode_to_slice(v.as_str().ok_or("order_pin")?, &mut d)?;
    Ok(d)
}

fn binding(n: usize, pins: &Value) -> Result<String> {
    let mut b = Vec::with_capacity(169);
    b.extend([64, 154, 1]);
    b.extend((n as u16).to_le_bytes());
    b.extend(digest(&pins[1])?);
    b.extend((BASE.len() as u32).to_le_bytes());
    b.extend(hex::decode(hash(BASE))?);
    b.extend(hex::decode(hash(&EDIT.repeat(n)))?);
    b.extend(digest(&pins[2])?);
    b.extend(digest(&pins[3])?);
    Ok(hash(&b))
}

fn report(control: Value, prep: [u64; 4], wire: usize, samples: Vec<[u64; 2]>) -> Result<Value> {
    let n = control["n"]
        .as_u64()
        .filter(|n| (1..=1024).contains(n))
        .ok_or("order_count")? as usize;
    let ledger = BASE.len() + n * EDIT.len();
    let frame = wire.checked_sub(ledger).ok_or("order_bytes")?;
    check(
        (4 + 10 * n..=wtn_zyme::book::fused::history::WIRE).contains(&frame)
            && control["oracle"][2] == hash(&[BASE, &EDIT.repeat(n)].concat())
            && !prep.contains(&0)
            && samples.len() == PAIRS,
        "order_domain",
    )?;
    let tag = binding(n, &control["pins"])?;
    let old: Vec<[u64; 6]> = serde_json::from_value(control["samples"].clone())?;
    let compare = |offset: usize| -> Result<Value> {
        let rows: Vec<_> = old
            .iter()
            .zip(&samples)
            .map(|(r, c)| [r[0], r[1], r[offset], r[offset + 1], c[0], c[1]])
            .collect();
        choice::assess(&rows).ok_or_else(|| "order_compare".into())
    };
    let wtn = compare(2)?;
    let split = compare(4)?;
    let common_peak = old
        .iter()
        .zip(&samples)
        .all(|(r, c)| r[3] == r[5] && r[5] == c[1] && r[3] == old[0][3]);
    let mut reasons = Vec::new();
    for (arm, stats) in [("wtn", &wtn), ("131", &split)] {
        for reason in stats["reasons"].as_array().ok_or("order_reasons")? {
            reasons.push(json!([arm, reason]));
        }
    }
    if common_peak {
        reasons.push(json!([154, "peak_unresolved"]))
    }
    let eligible = reasons.is_empty();
    let candidate = eligible.then_some(154);
    let measure = json!({
        "eligible":eligible,"reasons":reasons,"ratio_milli":wtn["ratio_milli"],
        "speed_1000x":eligible && wtn["speed_1000x"]==true,
        "memory_1000x":eligible && wtn["memory_1000x"]==true,
        "wtn":wtn,"131":split
    });
    Ok(json!({
        "schema":1,"task":"wtn-zyme#wtn_commit_order","op":154,"n":n,"tag":tag,
        "work":["same_prepared_ordered_commits","wtn.add+snapshot",131,154],
        "calls":[2*n,n,1],"stdin_B":wire,"warm":WARM,"samples":samples,"measure":measure,
        "costs":["elapsed_ns","peak_bytes"],"order":[["wtn",131,154],[154,131,"wtn"]],
        "prepare_fields":["compile_sequence_ns","forecast_ns","forecast_peak_B","bind_ns"],
        "prepare":prep,"prepare_separate":true,
        "equal":["ack_lf_view_exact","post_sha256_each_step","deals_final","needs_final"],
        "refused":["read_grant","stale_replay"],"atomic":"per_commit","control":control,
        "candidate":candidate,"retry":false,"promote":false,"dispatch":false,"authority":[]
    }))
}

pub(super) fn validate(
    v: &Value,
    n: usize,
    bins: &Value,
    basis: &Value,
    graph: &Value,
) -> Result<()> {
    let control = &v["control"];
    replies::validate(control, n, bins, basis)?;
    let samples = serde_json::from_value(v["samples"].clone())?;
    let prep = serde_json::from_value(v["prepare"].clone())?;
    let bytes = serde_json::from_value(v["stdin_B"].clone())?;
    let mut expected = report(control.clone(), prep, bytes, samples)?;
    if graph["files"].get(OBSERVE).is_some() {
        expected["observation"] = evidence(summary(n, &control["pins"], &control["oracle"]), n)?;
    }
    expected["basis"] = basis.clone();
    check(v == &expected, "order_evidence")
}

pub(in crate::native::duel) fn validate_series(
    graph: &Value,
    ledger: &Value,
    [chain, replies, order]: [&Value; 3],
) -> Result<()> {
    let bins = &ledger["raw"]["bins"];
    super::validate(chain, 16, bins, &isolation::basis(graph, ledger, chain)?)?;
    validate(
        order,
        16,
        bins,
        &isolation::basis(graph, ledger, order)?,
        graph,
    )?;
    check(
        order["control"] == *replies
            && chain["oracle"] == replies["oracle"]
            && chain["pins"] == replies["pins"],
        "order_cross_check",
    )
}

#[cfg(test)]
mod tests;
