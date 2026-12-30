use super::*;
use wtn_zyme::book::fused::history::reconcile::page;

pub(super) struct Trial<'a> {
    pub monitor: order::Monitor,
    pub meter: &'a Sampler,
    pub wt: &'a Path,
    pub zy: &'a Path,
    pub data: &'a [u8],
    pub steps: &'a [Unit],
    pub expected: &'a [u8],
    pub records: &'a [u8],
    pub grant: &'a str,
    pub frame: &'a [u8],
    pub query: &'a [u8],
}

fn add(total: &mut [u64; 2], out: launch::Output) -> Result<Vec<u8>> {
    total[0] = total[0].checked_add(out.costs[0]).ok_or("reply_ns")?;
    total[1] = total[1].max(out.costs[1]);
    consume(out)
}

impl Trial<'_> {
    fn commits(&self, root: &Path, native: bool) -> Result<[u64; 2]> {
        let mut costs = [0; 2];
        let mut rest = self.expected;
        let mut probe = self.monitor.begin();
        let (records, residue) = self.records.as_chunks::<RECORD_BYTES>();
        check(
            residue.is_empty() && records.len() == self.steps.len(),
            "reply_count",
        )?;
        for (i, (unit, row)) in self.steps.iter().zip(records).enumerate() {
            let size = u32::from_le_bytes(row[99..103].try_into()?) as usize;
            let (reply, tail) = rest.split_at_checked(size).ok_or("reply_size")?;
            let actual = if native {
                let mut cmd = Command::new(self.zy);
                cmd.arg("131").arg(root).args(&unit.args[3..]);
                add(
                    &mut costs,
                    self.meter.capture(cmd, root, &unit.input, size)?,
                )?
            } else {
                let mut ack = add(
                    &mut costs,
                    self.meter
                        .capture(launch::command(self.wt, 0, root)?, root, EDIT, 1024)?,
                )?;
                ack.extend(add(
                    &mut costs,
                    self.meter.capture(
                        launch::command(self.wt, 1, root)?,
                        root,
                        self.query,
                        WIDTH * 384,
                    )?,
                )?);
                ack
            };
            probe.push(&actual).map_err(|_| "observe_reply")?;
            check(actual == reply, "reply_bytes")?;
            launch::image(root, &self.data[..BASE.len() + (i + 1) * EDIT.len()])?;
            rest = tail;
        }
        check(rest.is_empty(), "reply_tail")?;
        self.monitor.confirm(probe)?;
        Ok(costs)
    }

    fn recover(&self, root: &Path, from: usize, limit: usize, corrupt: bool) -> Result<[u64; 2]> {
        let mut input = self.records.to_vec();
        if corrupt {
            *input.last_mut().ok_or("reply_empty")? ^= 1;
        }
        let n = self.steps.len();
        let args = [
            n.to_string(),
            hash(&input),
            self.grant.into(),
            hash(self.data),
            from.to_string(),
            limit.to_string(),
        ];
        let plan = page::quote(&args, &input[..]).map_err(|_| "reply_quote")?;
        let end = (from + limit).min(self.expected.len());
        check(
            plan[3] == from && plan[4] == end && plan[7] == self.expected.len(),
            "reply_cut",
        )?;
        let mut cmd = Command::new(self.zy);
        cmd.arg("153")
            .arg(root)
            .args(&args[..2])
            .arg(plan[2].as_str().ok_or("reply_token")?)
            .args(&args[4..])
            .args(&args[2..4])
            .arg(self.data.len().to_string())
            .arg(self.expected.len().to_string())
            .args(["25", "0", "8"])
            .arg((n * 9 * WIDTH).to_string());
        input.extend(self.frame);
        let out = if corrupt {
            launch::capture(cmd, root, &input, end - from)?
        } else {
            self.meter.capture(cmd, root, &input, end - from)?
        };
        let costs = out.costs;
        if corrupt {
            check(
                out.stdout.is_empty()
                    && out.status.code() == Some(1)
                    && out.stderr == format!("[-1,31,{}]\n", n - 1).as_bytes(),
                "reply_partial",
            )?;
        } else {
            check(consume(out)? == self.expected[from..end], "reply_recovered")?;
        }
        launch::image(root, self.data)?;
        Ok(costs)
    }

    pub(super) fn measure(
        &self,
        oracle: Value,
        pins: Value,
        prep: u64,
        mut ordered: Option<order::Run>,
    ) -> Result<Value> {
        let n = self.steps.len();
        let size = self.expected.len();
        let mut rows = Vec::with_capacity(PAIRS);
        let mut reads = Vec::with_capacity(PAIRS);
        for i in 0..WARM + PAIRS {
            let a = launch::fresh(BASE)?;
            let b = launch::fresh(BASE)?;
            let order = (i + WARM) % 2;
            if order == 1
                && let Some(run) = &mut ordered
            {
                run.sample(self, i)?;
            }
            let [x, y] = if order == 0 {
                [self.commits(&a.0, false)?, self.commits(&b.0, true)?]
            } else {
                let y = self.commits(&b.0, true)?;
                [self.commits(&a.0, false)?, y]
            };
            if order == 0
                && let Some(run) = &mut ordered
            {
                run.sample(self, i)?;
            }
            let read = self.recover(if order == 0 { &a.0 } else { &b.0 }, 0, size, false)?;
            if i == 0 {
                for root in [&a.0, &b.0] {
                    self.recover(root, 0, 1, true)?;
                    for (from, limit) in [(0, 1), (size / 2, 17), (size - 1, 256)] {
                        self.recover(root, from, limit, false)?;
                    }
                }
            }
            if i >= WARM {
                rows.push([(i - WARM) as u64, order as u64, x[0], x[1], y[0], y[1]]);
                reads.push(read);
            }
        }
        let wire = [
            n * (EDIT.len() + self.query.len()),
            self.steps.iter().map(|u| u.input.len()).sum(),
        ];
        let control = report(
            n,
            Evidence {
                oracle,
                pins,
                rows,
                wire,
            },
            prep,
            reads,
        )?;
        match ordered {
            None => Ok(control),
            Some(run) => run.finish(control),
        }
    }
}

pub(super) fn report(
    n: usize,
    evidence: Evidence,
    prep: u64,
    reads: Vec<[u64; 2]>,
) -> Result<Value> {
    let Evidence {
        oracle,
        pins,
        rows,
        wire,
    } = evidence;
    check(
        wire[0] == n * (EDIT.len() + WIDTH * REQUEST.len())
            && wire[1] > 0
            && rows.len() == PAIRS
            && reads.len() == PAIRS
            && reads.iter().all(|r| !r.contains(&0)),
        "reply_shape",
    )?;
    let stats = choice::assess(&rows).ok_or("reply_assess")?;
    let choice = (stats["eligible"] == true).then_some(131);
    Ok(json!({
        "schema":1,"task":"wtn-zyme#forecast_replies","op":153,"n":n,"oracle":oracle,"pins":pins,
        "work":["same_prepared_ordered_commits","wtn.add+snapshot",131,"sum_elapsed_ns","max_child_peak_B"],
        "calls":[2*n,n],"stdin_B":wire,"prepare_ns":prep,"warm":WARM,
        "equal":["forecast_152","ack_lf_view","deals_each_step","needs_each_step"],
        "measure":stats,"samples":rows,"candidate":choice,
        "recovery":{"op":153,"costs":["elapsed_ns","peak_bytes"],"samples":reads,
            "separate":true,"source_by_order":["wtn","131"],"full":true,
            "controls_per_source":["first","middle","last","last_changed_no_output"],
            "settled":null,"wire_observed":false},
        "dispatch":false,"promote":false,"retry":false,"authority":[]
    }))
}

pub(super) fn validate(v: &Value, n: usize, bins: &Value, basis: &Value) -> Result<()> {
    let evidence = evidence_for(v, n, bins)?;
    let prep = v["prepare_ns"].as_u64().ok_or("reply_prep")?;
    let reads = serde_json::from_value(v["recovery"]["samples"].clone())?;
    let mut expected = report(n, evidence, prep, reads)?;
    expected["basis"] = basis.clone();
    check(v == &expected, "reply_compare")
}

#[test]
fn decision_is_recomputed_and_recovery_cannot_replace_execution() {
    let a = hash(b"wtn");
    let b = hash(b"bridge");
    let bins = json!([a, b]);
    let basis = json!([1, 2, 3]);
    let oracle = json!(["wtn.add+snapshot", a, a, WIDTH, 100, a]);
    let pins = json!([b, b, b, b]);
    let wire = [EDIT.len() + WIDTH * REQUEST.len(), 87];
    let rows = (0..PAIRS as u64)
        .map(|i| [i, i % 2, 1000, 100, 1, 100])
        .collect();
    let facts = Evidence {
        oracle,
        pins,
        rows,
        wire,
    };
    let mut v = report(1, facts, 123, vec![[3000, 400]; PAIRS]).unwrap();
    v["basis"] = basis.clone();
    let verify = |w: &Value| validate(w, 1, &bins, &basis);
    verify(&v).unwrap();
    assert_eq!(v["candidate"], 131);
    assert_eq!(v["measure"]["speed_1000x"], true);
    assert_eq!(v["measure"]["memory_1000x"], false);
    for (path, change) in [
        ("/samples/0/5", json!(101)),
        ("/samples/1/1", json!(0)),
        ("/candidate", Value::Null),
        ("/recovery/samples/0/1", json!(0)),
        ("/recovery/settled", json!(true)),
        ("/measure/speed_1000x", json!(false)),
        ("/basis/1", json!(1)),
        ("/retry", json!(true)),
        ("/promote", json!(true)),
        ("/authority", json!([131])),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(path).unwrap() = change;
        assert!(verify(&bad).is_err(), "{path}");
    }
    assert!(validate(&v, 1, &json!([b, a]), &basis).is_err());
}
