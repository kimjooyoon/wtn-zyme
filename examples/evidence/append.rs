use super::{
    Channel,
    disk::{Samples, inputs, text, workload},
    host::*,
    joined::Plan,
    judge::{choose, combined, sha},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Case {
    before: Vec<u8>,
    after: Vec<u8>,
    plan: Plan,
    ack: Vec<u8>,
    answer: Vec<u8>,
    cut: usize,
}

impl Case {
    fn new(c: &mut Channel, train: bool) -> Self {
        let (rows, questions) = inputs(train);
        let mut seed = workload(if train { 32768 } else { 384 });
        for e in &mut seed {
            if matches!(e[0], 5 | 6) {
                e[2] += 20000;
            }
        }
        if !train {
            seed.extend([[2, 65535, 0, 1], [4, 65535, 0, 1]]);
        }
        let before = text(&seed);
        let plan = Plan::at(c, &rows, &questions, sha(&before));
        let cut = text(&rows).len();
        let (writes, reads) = plan.bytes.split_at(cut);
        let root = Stage::new();
        let p = root.dir("reference");
        add(&p, &before);
        check_bytes(&history(&p), &before);
        let ack = add(&p, writes);
        let answer = snapshot(&p, reads);
        let after = history(&p);
        check_bytes(&after, &[before.as_slice(), writes].concat());
        Self {
            before,
            after,
            plan,
            ack,
            answer,
            cut,
        }
    }

    fn seed(&self, stage: &Stage, mode: u64) -> PathBuf {
        let p = stage.dir(&mode.to_string());
        fs::write(p.join("market.deals"), &self.before).unwrap();
        p
    }

    fn verify(&self, p: &Path, got: &[u8]) -> Value {
        check_bytes(&history(p), &self.after);
        let receipt = self.plan.receipt(got, &self.ack, &self.answer);
        json!([digest(&[&self.before, &self.after]), receipt])
    }

    fn sample(&self, samples: &mut Samples, i: usize, rss: bool) -> Value {
        let stage = Stage::new();
        let mut modes = [
            Some(0),
            Some(70),
            Some(72),
            Some(74),
            Some(76),
            None,
            Some(78),
            Some(1),
        ];
        modes.rotate_left(i);
        super::joined::program::alternate(&mut modes, i, |v| v.unwrap_or(76));
        if rss {
            modes.reverse();
        }
        let (writes, reads) = self.plan.bytes.split_at(self.cut);
        let rev = sha(&self.before);
        let mut result = None;
        for route in modes {
            let mode = route.unwrap_or(76);
            let p = if route.is_none() {
                let p = stage.dir("view");
                fs::write(p.join("market.deals"), &self.before).unwrap();
                p
            } else {
                self.seed(&stage, mode)
            };
            let got = if mode == 1 {
                samples.measure(
                    "prior.78",
                    &mut self.plan.program.prior(&p),
                    &self.plan.program.bytes,
                    rss,
                )
            } else if mode == 78 {
                samples.measure(
                    "program.78",
                    &mut self.plan.program.host(&p),
                    &self.plan.program.bytes,
                    rss,
                )
            } else if route.is_none() {
                samples.measure("view.76", &mut self.plan.view(&p), &self.plan.bytes, rss)
            } else if mode >= 74 {
                let key = if mode == 74 { "bridge.74" } else { "bridge.76" };
                samples.measure(key, &mut self.plan.host(&p, mode), &self.plan.bytes, rss)
            } else {
                let (a, b, mut save, mut load) = if mode == 0 {
                    (
                        "wtn.add",
                        "wtn.snapshot",
                        wtn(&p, "add"),
                        wtn(&p, "snapshot"),
                    )
                } else {
                    let (a, b) = if mode == 70 {
                        ("bridge.70", "bridge.71")
                    } else {
                        ("bridge.72", "bridge.73")
                    };
                    let mut save = host(&p, mode);
                    save.arg(&rev).args(ALL.map(|v| v.to_string()));
                    (a, b, save, host(&p, mode + 1))
                };
                let ack = samples.measure(a, &mut save, writes, rss);
                check_bytes(&ack, &self.ack);
                let answer = samples.measure(b, &mut load, reads, rss);
                [ack, answer].concat()
            };
            let proof = self.verify(&p, &got);
            if let Some(prior) = result.replace(proof.clone()) {
                assert_eq!(prior, proof);
            }
        }
        result.unwrap()
    }

    fn holdout(&self, route: Option<u64>) -> Value {
        let stage = Stage::new();
        let p = self.seed(&stage, route.unwrap_or(76));
        let host = || match route {
            Some(78) => self.plan.program.host(&p),
            Some(1) => self.plan.program.prior(&p),
            Some(mode) => self.plan.host(&p, mode),
            None => self.plan.view(&p),
        };
        let request = if matches!(route, Some(1 | 78)) {
            &self.plan.program.bytes
        } else {
            &self.plan.bytes
        };
        let got = run(&mut host(), request);
        let proof = self.verify(&p, &got);
        let rejected = pipe(&mut host(), request);
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert_eq!(decode(&rejected.stderr), json!([-1, 19, 0]));
        check_bytes(&history(&p), &self.after);
        proof
    }
}

pub(super) fn bench(c: &mut Channel) -> Value {
    let train = Case::new(c, true);
    let mut samples = Samples::default();
    let mut witness = None;
    for i in 0..5 {
        for rss in [false, true] {
            let v = train.sample(&mut samples, i, rss);
            if let Some(prior) = witness.replace(v.clone()) {
                assert_eq!(prior, v);
            }
        }
    }
    let mut report = samples.result(true);
    report["baseline"] = combined(&report);
    report["route"] = json!([70, 71, 74].map(|m| choose(c, &report, m)));
    let holdout = Case::new(c, false);
    let mode = report["route"][2][0].as_u64().unwrap();
    report["witness"] = json!([witness, holdout.holdout(Some(mode))]);
    report["view_bin"] = json!([witness, holdout.holdout(None)]);
    assert_eq!(report["view_bin"], report["witness"]);
    let program = holdout.holdout(Some(78));
    assert_eq!(program, report["witness"][1]);
    assert_eq!(program, holdout.holdout(Some(1)));
    report["program"] = json!([
        [train.plan.program.witness(), witness],
        [holdout.plan.program.witness(), program]
    ]);
    report["holdout"] = json!([mode, 19]);
    report
}
