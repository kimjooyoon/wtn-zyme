use super::{
    Compared, Graph, Index, Result, Value,
    cards::{Card, Cards},
    json,
    read::row,
    require,
    score::{self, Pair},
};
use crate::native::duel::assess_single;
mod cost;
pub(super) use cost::BatchCosts;

pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat/batch.rs";
pub(super) const TEST: &str = "wtn-zyme/source/src/advance/repeat/batch/tests.rs";
pub(super) const MODEL: &str = "wtn-zyme/proof/ledger/replica_batch.smt2";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replica_batch.smt2",
    include_bytes!("../../../../proof/ledger/replica_batch.smt2"),
);

const OPS: [u64; 4] = [126, 127, 130, 138];
const NAMES: [&str; 4] = [
    "phase_sweep",
    "phase_batch",
    "phase_program",
    "phase_ingest",
];
const IDS: [&str; 4] = ["batch_126", "batch_127", "batch_130", "batch_138"];
const PARTS: [&str; 2] = ["train", "holdout"];
const WTN: &str = "wtn.snapshot";

pub(crate) fn link(g: &mut Graph) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for name in NAMES {
        for id in [format!("wtn-zyme#{name}"), format!("wtn-zyme#{name}_costs")] {
            for path in [
                FILE,
                super::FILE,
                super::strata::FILE,
                super::limits::FILE,
                "wtn-zyme/source/src/advance/repeat/view.rs",
                "wtn-zyme/source/src/advance/repeat/score.rs",
                "wtn-zyme/source/src/plan/work/request.rs",
                "wtn-zyme/source/src/native/duel/columns/samples/images.rs",
                "wtn-zyme/source/src/native/duel/phase/sweep.rs",
                "wtn-zyme/source/src/native/duel/phase/sweep/program.rs",
                "wtn-zyme/source/src/native/duel/phase/sweep/ingest.rs",
            ] {
                g.data.link(&id, "src", path)
            }
            g.data.link(&id, "test", TEST);
            if g.data.files.contains(cost::FILE) {
                g.data.link(&id, "src", cost::FILE);
            }
            g.data.link(&id, "checked_by", MODEL);
        }
    }
}

pub(super) fn enabled(g: [&Graph; 2], reads: bool) -> Result<bool> {
    let on = g[0].data.files.contains(FILE);
    require(
        (!on || reads)
            && g.iter().all(|v| {
                [FILE, TEST, MODEL]
                    .into_iter()
                    .all(|p| v.data.files.contains(p) == on)
            }),
        "replica_batch_version",
    )?;
    Ok(on)
}

pub(crate) fn known(id: &str) -> bool {
    IDS.contains(&id)
}

fn identity(g: &Graph, i: usize, part: &str) -> Result<String> {
    let name = NAMES[i];
    let stdin = i == 3;
    let get = |field: &str| row(g, name, part, field, 2);
    let input = get(if stdin {
        "source_B_rows_positions"
    } else {
        "batch"
    })?;
    let tags = get(if stdin {
        "source_revision_seal_reply_receipt"
    } else {
        "bindings"
    })?;
    let scope = score::row(g, name, "scope")?;
    let proof = score::row(g, name, "proof")?;
    let mut shape = input.clone();
    require(
        scope[2] == json!(["WTN.snapshot", OPS[i]])
            && scope[if stdin { 3 } else { 6 }]
                == if stdin {
                    "identical_stdin"
                } else {
                    "prepared_requests"
                }
            && crate::record::digest(&proof[3])
            && shape.as_array().is_some_and(|r| r.len() == 8)
            && tags
                .as_array()
                .is_some_and(|r| r.len() == 8 && r[3..].iter().all(crate::record::digest)),
        "replica_batch_binding",
    )?;
    if !stdin {
        require(
            shape[7].as_u64().is_some_and(|v| v > 0),
            "replica_batch_compile",
        )?;
        shape.as_array_mut().unwrap().pop();
    }
    if i >= 2 {
        let key = NAMES[i - 1];
        let prev = row(g, key, part, "bindings", 2)?;
        let prior = row(g, key, part, "batch", 2)?;
        if stdin {
            require(
                tags[3] == prev[5]
                    && tags[4] == prev[3]
                    && tags[5] == prev[4]
                    && tags[6] == prev[6]
                    && tags[7] == prev[7]
                    && shape[3][0] == prior[6][0]
                    && shape[3][2] == prior[5][2]
                    && shape[5] == prior[6][1]
                    && shape[7] == prior[6][2],
                "replica_batch_inverse",
            )?;
        } else {
            require(
                [3, 5, 6].iter().all(|&k: &usize| tags[k] == prev[k])
                    && (3..=5).all(|k| shape[k] == prior[k])
                    && [0usize, 2, 3]
                        .into_iter()
                        .all(|k| shape[6][k] == prior[6][k])
                    && shape[6][1]
                        .as_u64()
                        .zip(prior[6][1].as_u64())
                        .is_some_and(|(a, b)| a < b),
                "replica_batch_program",
            )?;
        }
    }
    score::identity(&json!([scope, proof, part, shape, tags]))
}

fn contrast(old: &Pair, new: &Pair) -> Result<Pair> {
    let mut out = *new;
    for (from, to) in old.iter().zip(&mut out) {
        for (a, b) in from.iter().zip(to) {
            require(a[..4] == b[..4], "replica_batch_shared_wtn")?;
            b[2] = a[4];
            b[3] = a[5];
        }
    }
    Ok(out)
}

fn observe(cards: &mut [Card; 4], i: usize, key: String, pairs: &[Pair; 4]) -> Result<()> {
    let direct = contrast(&pairs[1], &pairs[2])?;
    contrast(&pairs[2], &pairs[3])?;
    for (j, c) in cards.iter_mut().enumerate() {
        for k in 0..2 {
            let measured = assess_single(&pairs[j][k]).ok_or("replica_batch_samples")?;
            c.batch
                .get_or_insert_with(Default::default)
                .record(i, k, &measured)?;
            c.arm[k] &= measured["eligible"] == true;
            if j == 2 {
                let v = assess_single(&direct[k]).ok_or("replica_batch_contrast")?;
                c.arm[k] &= v["reasons"]
                    .as_array()
                    .is_some_and(|r| r.iter().all(|x| x == "no_drop_gt_3pct"));
            }
        }
        c.observe(
            PARTS[i],
            &pairs[j],
            score::identity(&json!([key, OPS[j]]))?,
            true,
        )?;
        if j == 2 {
            c.observe(
                ["train_127", "holdout_127"][i],
                &direct,
                score::identity(&json!([key, 127, 130]))?,
                false,
            )?;
        }
    }
    Ok(())
}

pub(super) fn extend(g: [&Graph; 2], images: &Compared, out: &mut Cards) -> Result<()> {
    let mut cards = OPS.map(|op| Card {
        arm: [true; 2],
        op: Some(op),
        ..Default::default()
    });
    for (card, id) in cards.iter_mut().zip(IDS) {
        card.guard(g, images, "ledger", id)?;
    }
    for (i, part) in PARTS.into_iter().enumerate() {
        let mut subject = vec![];
        for k in 0..NAMES.len() {
            let a = identity(g[0], k, part)?;
            require(a == identity(g[1], k, part)?, "replica_batch_work")?;
            subject.push(a);
        }
        let [a, b, c, d] = NAMES.map(|name| score::samples(g, name, part));
        observe(
            &mut cards,
            i,
            score::identity(&json!(subject))?,
            &[a?, b?, c?, d?],
        )?;
        for (card, name) in cards[..3].iter_mut().zip(NAMES) {
            let cost = card.batch.as_mut().ok_or("batch_cost")?;
            for (k, h) in g.into_iter().enumerate() {
                cost.compile(i, k, &row(h, name, part, "batch", 2)?[7])?;
            }
        }
    }
    for (i, card) in cards.into_iter().enumerate() {
        for (h, pass) in g.into_iter().zip(card.arm) {
            let v = &score::row(h, NAMES[i], "route")?[2];
            require(
                v["selected"] == json!(pass.then_some(OPS[i]))
                    && v["fallback"] == WTN
                    && v["authority"] == json!([])
                    && ["retry", "promote", "dispatch"]
                        .iter()
                        .all(|k| v[k] == false),
                "replica_batch_route",
            )?;
        }
        require(
            out.insert(IDS[i].into(), card).is_none(),
            "replica_batch_duplicate",
        )?;
    }
    Ok(())
}

const REQUESTS: [&str; 3] = ["window", "mixed", "stdin"];
const CHOICES: [&[usize]; 3] = [&[0], &[2, 1], &[3]];
pub(super) fn request(args: &[Value]) -> bool {
    args.is_empty()
        || matches!(args,[k] if k.as_str().is_some_and(|v|REQUESTS.contains(&v)))
        || cost::request(args).is_some()
}
impl Index {
    pub(super) fn has_batch(&self) -> bool {
        IDS.iter().all(|id| self.series[2].contains_key(*id))
    }
    fn selected(&self, k: usize) -> Option<usize> {
        CHOICES[k].iter().copied().find(|&i| {
            self.series[2]
                .get(IDS[i])
                .is_some_and(|c| c.reason().is_none())
        })
    }

    pub(super) fn batch(&self, args: &[Value]) -> Option<Vec<Value>> {
        if !request(args) {
            return None;
        }
        if !self.has_batch() {
            return Some(vec![json!([
                "hold",
                "batch_evidence_required",
                "dispatch",
                false
            ])]);
        }
        if let Some((arm, part)) = cost::request(args) {
            return cost::page(self, arm, part);
        }
        let mut out = vec![json!([
            "phase_counts",
            "one_snapshot",
            "no_dispatch",
            "no_retry",
            "no_promotion"
        ])];
        for (k, name) in REQUESTS.into_iter().enumerate() {
            if !args.is_empty() && args[0] != name {
                continue;
            }
            let win = self.selected(k);
            let claim = win
                .map(|i| self.series[2][IDS[i]].thousand())
                .unwrap_or_default();
            out.push(json!([
                name,
                if k == 2 {
                    "identical_stdin"
                } else {
                    "prepared_excludes_compile"
                },
                win.map(|i| OPS[i]),
                claim,
                ["work", ["replicate", "batch", name]]
            ]));
            if args.is_empty() {
                continue;
            }
            out.push(json!(["op", "runs", "hold", "1000x_ns_B", "evidence"]));
            for &i in CHOICES[k] {
                let c = &self.series[2][IDS[i]];
                out.push(json!([
                    OPS[i],
                    c.arm,
                    c.reason(),
                    c.thousand(),
                    ["work", ["replicate", "ledger", IDS[i]]]
                ]));
                for run in 0..2 {
                    out.push(json!([
                        "work",
                        ["replicate", "strata", "ledger", run, IDS[i]]
                    ]));
                }
                for part in PARTS {
                    out.push(json!(["work", ["pairs", NAMES[i], part]]));
                    out.push(json!([
                        "work",
                        ["replicate", "batch", "cost", OPS[i], part]
                    ]));
                }
            }
        }
        out.push(json!(["proof", PROOF.0, crate::hash(PROOF.1)]));
        out.push(json!(["work", ["replicate", "images"]]));
        Some(out)
    }

    pub(crate) fn batch_routes(&self, rows: &mut [Value]) -> Option<()> {
        if !self.has_batch() {
            return Some(());
        }
        for row in rows {
            if row[1] != "route" {
                continue;
            }
            let Some(i) = NAMES.iter().position(|&s| s == row[0]) else {
                continue;
            };
            let c = &self.series[2][IDS[i]];
            let [ns, rss] = c.thousand();
            let request = REQUESTS[[0, 1, 1, 2][i]];
            row[2] = json!({"authority":[],"dispatch":false,"retry":false,"promote":false,
                "selected":c.reason().is_none().then_some(OPS[i]),"decision":c.reason().unwrap_or("validated"),
                "fallback":WTN,"speed_1000x":ns,"memory_1000x":rss,"next":["work",["replicate","batch",request]]});
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
