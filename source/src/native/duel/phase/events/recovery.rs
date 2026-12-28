use super::*;
use wtn_zyme::Agent;
pub(in crate::native) mod history;
mod proof;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/recovery.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_recovery.smt2",
    include_bytes!("../../../../../../proof/ledger/event_recovery.smt2"),
);
const LABEL: &str = "event_recovery";
const TRIALS: [usize; 2] = [0, 5];

struct Shot {
    key: String,
    plan: Vec<u8>,
    want: Vec<u8>,
    scan: usize,
}

impl Shot {
    fn new(ticket: &Value, image: &[u8], states: &[u8], scan: usize) -> Result<Self> {
        let key = ticket[2].as_str().ok_or("cuts_key")?.to_owned();
        let plan = serde_json::to_vec(&ticket[3])?;
        let mut want = serde_json::to_vec(&json!([117,key,states,hash(image),image.len(),scan,
            {"attribution":null,"authority":[],"dispatch":false,"durability":null,"retry":false}]))?;
        want.push(10);
        Ok(Self {
            key,
            plan,
            want,
            scan,
        })
    }

    fn run(&self, zy: &Path, dir: &Path, len: usize, meter: Option<&Path>) -> Result<[u64; 2]> {
        let mut c = Command::new(zy);
        c.arg("117").arg(dir).arg(&self.key).arg(len.to_string());
        let result = if let Some(bin) = meter {
            let mut m = Command::new(bin);
            m.arg(c.get_program()).args(c.get_args());
            launch::isolated(m, dir, &self.plan, self.want.len())?
        } else {
            launch::capture(c, dir, &self.plan, self.want.len())?
        };
        check(
            result.status.success() && result.stderr.is_empty() && result.stdout == self.want,
            "cuts_result",
        )?;
        Ok(result.costs)
    }

    fn spec(&self) -> Value {
        json!([self.key, hash(&self.plan), hash(&self.want)])
    }
}

pub(super) fn single(zy: &Path, dir: &Path, post: &[u8], ticket: &Value, ok: bool) -> Result<()> {
    let s = Shot::new(
        ticket,
        post,
        &[u8::from(ok)],
        if ok { post.len() } else { 0 },
    )?;
    s.run(zy, dir, post.len(), None)?;
    Ok(())
}

struct Case {
    ledger: Vec<u8>,
    windows: Vec<usize>,
    singles: Vec<Shot>,
    joined: Shot,
    views: Vec<Vec<u8>>,
}

fn costs(items: &[Shot]) -> [usize; 4] {
    let mut sums = [items.len(), 0, 0, 0];
    for item in items {
        sums[1] += item.plan.len();
        sums[2] += item.want.len();
        sums[3] += item.scan;
    }
    sums
}

impl Case {
    fn spec(&self) -> Result<Value> {
        let digests: Vec<_> = self
            .singles
            .iter()
            .chain([&self.joined])
            .map(Shot::spec)
            .collect();
        Ok(json!([
            hash(&self.ledger),
            hash(&serde_json::to_vec(&digests)?),
            costs(&self.singles),
            costs(std::slice::from_ref(&self.joined))
        ]))
    }

    fn run(&self, joined: bool, zy: &Path, dir: &Path, meter: Option<&Path>) -> Result<[u64; 2]> {
        let shots = if joined {
            std::slice::from_ref(&self.joined)
        } else {
            &self.singles[..]
        };
        let mut total = [0u64; 2];
        for s in shots {
            let [ns, peak] = s.run(zy, dir, self.ledger.len(), meter)?;
            total[0] = total[0].checked_add(ns).ok_or("cuts_elapsed")?;
            total[1] = total[1].max(peak);
        }
        launch::image(dir, &self.ledger)?;
        Ok(total)
    }

    fn pairs(&self, zy: &Path, meter: &Path) -> Result<Vec<Row>> {
        let dir = launch::fresh(&self.ledger)?;
        let mut rows = Vec::with_capacity(PAIRS);
        for j in 0..WARM + PAIRS {
            let first = (j + WARM) % 2;
            let mut v = [[0; 2]; 2];
            for arm in [first, 1 - first] {
                v[arm] = self.run(arm == 1, zy, &dir.0, Some(meter))?;
            }
            if j >= WARM {
                rows.push([
                    (j - WARM) as u64,
                    first as u64,
                    v[0][0],
                    v[0][1],
                    v[1][0],
                    v[1][1],
                ]);
            }
        }
        Ok(rows)
    }
}

#[derive(Default)]
pub(super) struct Audit(Vec<Case>);

impl Audit {
    pub(super) fn stages(
        &mut self,
        ledger: &[u8],
        stages: Vec<(usize, Value, Vec<u8>)>,
    ) -> Result<()> {
        let mut ids = vec![];
        let mut tickets = vec![];
        let mut views = vec![];
        for (id, ticket, view) in stages {
            ids.push(id);
            tickets.push(ticket);
            views.push(view);
        }
        self.push(ledger, tickets, views, None)?;
        self.0.last_mut().ok_or("resume_missing")?.windows = ids;
        Ok(())
    }

    pub(super) fn push(
        &mut self,
        ledger: &[u8],
        tickets: Vec<Value>,
        views: Vec<Vec<u8>>,
        zy: Option<&Path>,
    ) -> Result<()> {
        let mut states = vec![2; tickets.len()];
        *states.last_mut().ok_or("cuts_empty")? = 1;
        let all = Agent::open(None)
            .map_err(|_| "cuts_init")?
            .request(&json!([64, 117, tickets]))
            .map_err(|_| "cuts_join")?;
        let mut singles = Vec::new();
        let mut end = 0;
        for (ticket, state) in tickets.iter().zip(&states) {
            let w = &ticket[3][2][0];
            check(w[0] == end, "cuts_gap")?;
            let width = usize::try_from(w[1].as_u64().ok_or("cuts_width")?)?;
            end += width;
            check(
                end <= ledger.len()
                    && w[2] == hash(&ledger[..end - width])
                    && w[4] == hash(&ledger[end - width..end]),
                "cuts_binding",
            )?;
            singles.push(Shot::new(ticket, ledger, &[*state], end)?);
        }
        check(end == ledger.len(), "cuts_end")?;
        let joined = Shot::new(&all, ledger, &states, end)?;
        let case = Case {
            ledger: ledger.to_vec(),
            windows: vec![],
            singles,
            joined,
            views,
        };
        if let Some(zy) = zy {
            let dir = launch::fresh(ledger)?;
            for arm in [false, true] {
                case.run(arm, zy, &dir.0, None)?;
            }
        }
        self.0.push(case);
        Ok(())
    }

    fn seal(&self) -> Result<String> {
        let specs: Vec<_> = self.0.iter().map(Case::spec).collect::<Result<_>>()?;
        Ok(hash(&serde_json::to_vec(&specs)?))
    }

    pub(super) fn collect(&self, zy: &Path, meter: &Path) -> Result<Value> {
        let proof = proof::verify(true)?;
        let mut series = vec![];
        for id in TRIALS {
            let c = &self.0[id];
            series.push(json!([c.spec()?, c.pairs(zy, meter)?]));
        }
        Ok(json!([proof, self.seal()?, series]))
    }

    pub(super) fn replay(&self, raw: &Value) -> Result<Vec<Value>> {
        let [proof, seal, series] = raw.as_array().ok_or("cuts_raw")?.as_slice() else {
            return Err("cuts_raw".into());
        };
        check(
            *proof == proof::verify(false)?
                && *seal == self.seal()?
                && series.as_array().is_some_and(|a| a.len() == TRIALS.len()),
            "cuts_receipt",
        )?;
        let mut rows = vec![
            json!([LABEL, "proof", PROOF.0, proof]),
            json!([
                LABEL,
                "corpus",
                self.0.len(),
                self.0.iter().map(|v| v.singles.len()).sum::<usize>(),
                seal
            ]),
            json!([LABEL,"contract",117,"individual_117","joined_117","prepared_tickets","equal_ordered_states_head_image","sum_elapsed_ns","max_process_peak_B",PAIRS,choice::LIMIT_BP,{"wtn_timed":false,"retry":false,"dispatch":false}]),
            json!([
                LABEL,
                "layout",
                ["calls", "stdin_B", "stdout_B", "prefix_scan_B"],
                ["min", "p50", "p95", "p99", "max", "spread_bp"],
                "floor_milli"
            ]),
        ];
        let mut results = vec![];
        for (i, id) in TRIALS.into_iter().enumerate() {
            let record = &series[i];
            let spec = self.0[id].spec()?;
            check(
                record.as_array().is_some_and(|a| a.len() == 2)
                    && record[0] == spec
                    && record[1].as_array().is_some_and(|a| a.len() == PAIRS),
                "cuts_case",
            )?;
            let values: Vec<Row> = serde_json::from_value(record[1].clone())?;
            let m = choice::assess(&values).ok_or("cuts_pairs")?;
            let part = PARTS[i];
            rows.push(json!([
                LABEL,
                part,
                id,
                spec,
                format!("/ledger/raw/phase/3/3/2/{i}/1")
            ]));
            for j in 0..2 {
                rows.push(json!([
                    LABEL,
                    part,
                    117,
                    m["metrics"][j],
                    m["baseline"][j],
                    m["candidate"][j],
                    m["ratio_milli"][j]
                ]));
            }
            rows.push(json!([
                LABEL,
                part,
                117,
                m["eligible"],
                m["reasons"],
                m["speed_1000x"],
                m["memory_1000x"]
            ]));
            results.push(m);
        }
        rows.insert(
            0,
            json!([LABEL, "route", route(117, "individual_117", &results)]),
        );
        Ok(rows)
    }
}

pub(in crate::native) fn probe() -> Result<Value> {
    let zy = path("ZYME_BRIDGE")?;
    let (control, a) = corpus::controls(Some((&path("WTN")?, &zy)))?;
    let raw = a.collect(&zy, &path("ZYME_METER")?)?;
    Ok(
        json!({"control":control,"pages":a.replay(&raw)?,"raw":raw,"dispatch":false,"retry":false,"authority":[],"promote":false}),
    )
}

#[cfg(test)]
#[test]
fn only_complete_ordered_equal_work_can_select_a_read_route() {
    let (_, a) = corpus::controls(None).unwrap();
    let mut trials = Vec::new();
    for id in TRIALS {
        let rows: Vec<_> = (0..PAIRS)
            .map(|i| json!([i, i % 2, 10000, 5000, 10, 5]))
            .collect();
        trials.push(json!([a.0[id].spec().unwrap(), rows]));
    }
    let raw = json!([proof::verify(false).unwrap(), a.seal().unwrap(), trials]);
    let page = a.replay(&raw).unwrap();
    assert!(
        page.iter()
            .all(|r| serde_json::to_vec(r).unwrap().len() < 512)
    );
    let pick = &page[0][2];
    assert_eq!(pick["selected"], 117);
    assert_eq!(pick["authority"], json!([]));
    for k in ["promote", "dispatch", "retry"] {
        assert_eq!(pick[k], false)
    }
    let mut envelope = super::tests::fixture();
    envelope.as_array_mut().unwrap().push(raw.clone());
    assert!(super::replay(&envelope).unwrap().ends_with(&page));
    envelope.as_array_mut().unwrap().push(Value::Null);
    assert!(super::replay(&envelope).is_err());
    for (path, value) in [
        ("/1", json!("unbound")),
        ("/0/1", json!(143)),
        ("/0/2", json!("proof")),
        ("/2/0/0", raw[2][1][0].clone()),
        ("/2/1/0/3/3", json!(0)),
        ("/2/0/1/0/1", json!(1)),
        ("/2/0/1/0/3", json!(0)),
        ("/2/0/1/0/4", json!(0)),
    ] {
        let mut changed = raw.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(a.replay(&changed).is_err(), "{path}");
    }
    let mut changed = raw;
    changed[2][1][1][0][5] = json!(5001);
    let blocked = a.replay(&changed).unwrap();
    assert_eq!(blocked[0][2]["decision"], "holdout");
    assert!(blocked[0][2]["selected"].is_null());
    assert_eq!(blocked[0][2]["speed_1000x"], false);
    changed[2][1][1].as_array_mut().unwrap().pop();
    assert!(a.replay(&changed).is_err());
}
