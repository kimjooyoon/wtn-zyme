use super::{Result, Value, check, hash, image, json};
use std::io::Write;

pub(super) fn answers(rev: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for who in 0..=image::LAST {
        let has = match (rev, who) {
            (66, 0) | (72, 5) => 0,
            (72, 2) => 129,
            (72, 3) => 76,
            (72, 0) => 87,
            _ => 100 + who,
        };
        writeln!(
            bytes,
            r#"{{"can_withdraw":null,"has":{has},"held":[],"today":0,"who":"a{who}"}}"#
        )
        .unwrap();
    }
    bytes
}

fn digest(v: &Value) -> String {
    hash(&serde_json::to_vec(v).unwrap())
}

type Owner = [u64; 4];

struct Image {
    root: Value,
    rev: u64,
    seal: String,
    rows: Vec<[u64; 4]>,
}

impl Image {
    fn new(rev: u64) -> Result<Self> {
        let root = image::root(&answers(rev), rev)?;
        let rows = serde_json::from_value(root[2].clone())?;
        let seal = digest(&json!(["root/1", 1, rev, rows]));
        Ok(Self {
            root,
            rev,
            seal,
            rows,
        })
    }
    fn handle(&self, who: Owner) -> Value {
        json!([self.rev, digest(&json!(["reader/1", self.seal, who]))])
    }
    fn cursor(&self, who: Owner, at: usize) -> Value {
        json!([at, digest(&json!(["scan/1", self.handle(who), at]))])
    }
    fn at(&self, id: u64) -> Value {
        json!(self.rows.iter().find(|r| r[0] == id))
    }
}

pub(super) struct Case {
    pub input: Vec<u8>,
    pub spec: Value,
}

fn reader(i: u64) -> Owner {
    [1, i, i, 1]
}

impl Case {
    pub fn make(op: u16, id: &str) -> Result<Self> {
        let old = Image::new(66)?;
        let new = Image::new(72)?;
        let mut steps = Vec::new();
        let mut answers_given = Vec::new();
        let mut issue = |q: Value, v: Value| {
            steps.push(q);
            answers_given.push(v)
        };
        let mut workers = 0;
        let cohort = (1..=256).map(reader).collect::<Vec<_>>();
        match op {
            960 => {
                for view in [&old, &new] {
                    let handles = cohort.iter().map(|&r| view.handle(r)).collect::<Vec<_>>();
                    workers = handles
                        .iter()
                        .map(|h| h[1].as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .len();
                    check(workers == 256, "epoch_workers")?;
                    issue(json!([op, view.rev, cohort]), json!([view.rev, handles]));
                }
            }
            969 => {
                let mut from = Vec::new();
                let mut to = Vec::new();
                let mut held = Vec::new();
                let mut replacements = Vec::new();
                for &who in &cohort {
                    let at = (who[1] % 60 + 1) as usize;
                    let dest = reader(who[1] + 256);
                    from.push(json!([who, old.handle(who), old.cursor(who, at)]));
                    held.push(json!([dest, old.handle(dest), old.cursor(dest, at)]));
                    to.push(dest);
                    replacements.push(json!([old.handle(dest), old.cursor(dest, at)]))
                }
                workers = to.iter().collect::<std::collections::BTreeSet<_>>().len();
                issue(
                    json!([op, [66, 72], from, to]),
                    json!({"replacements":replacements,"release_revisions":[]}),
                );
                let retired = vec![Value::Null; workers];
                issue(
                    json!([op, [66, 72], held, retired]),
                    json!({"replacements":retired,"release_revisions":[66]}),
                );
            }
            _ => {
                for (i, &who) in cohort.iter().enumerate() {
                    let who = if matches!(op, 962 | 965) {
                        reader((i / 2 + 1) as u64)
                    } else {
                        who
                    };
                    let view = if i % 2 == 0 { &old } else { &new };
                    let rev = view.rev;
                    let h = view.handle(who);
                    match op {
                        961 => {
                            let absent = if rev == 66 { 0 } else { 5 };
                            issue(
                                json!([op, rev, who, h, [2, 3, 2, absent, 82]]),
                                json!([
                                    rev,
                                    [view.at(2), view.at(3), view.at(2), null, null],
                                    [absent, 82]
                                ]),
                            );
                        }
                        962 => {
                            let at = if i % 2 == 0 { 0 } else { 2 };
                            let start = (at > 0).then(|| old.cursor(who, at));
                            let count = if at == 0 { 2 } else { 62 };
                            let tail = (at == 0).then(|| old.cursor(who, 2));
                            if i < 32 {
                                issue(
                                    json!([op, 66, who, old.handle(who), start, count]),
                                    json!([66, &old.rows[at..at + count], tail]),
                                );
                            }
                        }
                        963 => {
                            let subset = view.rows.iter().filter(|r| r[0] < 6).collect::<Vec<_>>();
                            let size = serde_json::to_vec(&subset)?.len();
                            let budget = size - usize::from(i % 4 < 2);
                            issue(
                                json!([op, rev, who, h, [0, 6], budget]),
                                json!([rev, subset.len(), subset[0][0], size, budget == size]),
                            );
                        }
                        964 => {
                            let g = 2 + (i as u64 / 2) % 2;
                            let matches = view
                                .rows
                                .iter()
                                .filter(|r| r[2] == g)
                                .map(|r| (r[0], [r[3], r[1]]))
                                .collect::<Vec<_>>();
                            issue(
                                json!([op, rev, who, h, [g, null], ["value", "part"]]),
                                json!([rev, matches]),
                            );
                        }
                        965 => {
                            let (visible, response) = if rev == 66 {
                                (json!([66]), json!(["wait", 72]))
                            } else {
                                (json!([72, 66]), json!(["ready", h]))
                            };
                            issue(json!([op, who, [1, 72], visible]), response);
                        }
                        966 => {
                            issue(
                                json!([
                                    op,
                                    who,
                                    [66, old.handle(who)],
                                    [72, new.handle(who)],
                                    [6, 5, 3, 2, 0]
                                ]),
                                json!({"from":66,"to":72,"added":[new.at(0)],"removed":[5],"changed":[new.at(3),new.at(2)]}),
                            );
                        }
                        967 => {
                            let current = [1, who[1], who[2], if rev == 66 { 1 } else { 2 }];
                            let cursor = old.cursor(who, 3);
                            let expected = if rev == 66 {
                                json!(["resume", h, cursor])
                            } else {
                                json!(["restart", new.handle(current), null])
                            };
                            issue(json!([op, rev, current, old.handle(who), cursor]), expected);
                        }
                        968 => {
                            let mut totals = Vec::new();
                            for g in [2, 3, 5] {
                                let rows = view.rows.iter().filter(|r| r[2] == g);
                                totals.push([
                                    g,
                                    rows.clone().count() as u64,
                                    rows.map(|r| r[3]).sum::<u64>(),
                                ]);
                            }
                            issue(
                                json!([op, rev, who, h, [0, 1, 2, 3], [2, 3, 5]]),
                                json!([rev, totals]),
                            );
                        }
                        _ => return Err("epoch_op".into()),
                    }
                }
            }
        }
        let input = serde_json::to_vec(&json!([75, old.root, steps]))?;
        let output = serde_json::to_vec(&json!([64, 105, answers_given, false]))?;
        check(
            input.len() < 1 << 20 && output.len() <= 65536,
            "epoch_extent",
        )?;
        let spec = json!([
            id,
            op,
            input.len(),
            hash(&input),
            hash(&output),
            [steps.len() + 1, 2],
            output.len(),
            hash(&answers(72)),
            workers
        ]);
        Ok(Self { input, spec })
    }

    pub fn verify(&self, value: &Value, arm: usize, [ns, peak]: [u64; 2]) -> Result<[u64; 3]> {
        let [calls, digest, size, reply, rss] =
            value.as_array().ok_or("epoch_response")?.as_slice()
        else {
            return Err("epoch_response".into());
        };
        check(
            arm < 2
                && *calls == self.spec[5][arm]
                && *digest == self.spec[4]
                && *size == self.spec[6]
                && *reply == self.spec[7],
            "epoch_equivalence",
        )?;
        Ok([
            ns,
            peak,
            rss.as_u64().filter(|n| *n > 0).ok_or("epoch_rss")?,
        ])
    }
}
