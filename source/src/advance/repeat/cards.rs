use super::score::{self, Cost, row, samples};
use super::{Compared, Graph, Result, Value, json, plan, require};
use crate::native::duel::columns::samples::images::Scope;
use std::collections::BTreeMap;
use wtn_zyme::book::decision::TABLES;

#[derive(Default)]
pub(super) struct Card {
    pub costs: Vec<(&'static str, Cost)>,
    pub arm: [bool; 2],
    pub blocked: Option<String>,
    pub program: Option<Value>,
    pub op: Option<u64>,
    pub inputs: Scope,
}

impl Card {
    fn guard(&mut self, g: [&Graph; 2], images: &Compared, set: &str, id: &str) -> Result<()> {
        self.inputs = g[0].paired.inputs(set, id).ok_or("replica_inputs")?;
        require(
            g[1].paired.inputs(set, id) == Some(self.inputs),
            "replica_inputs",
        )?;
        self.blocked = images.veto(self.inputs);
        Ok(())
    }
    pub fn reason(&self) -> Option<&str> {
        self.blocked
            .as_deref()
            .or_else(|| self.costs.iter().find_map(|(_, m)| m.reason.as_deref()))
            .or_else(|| {
                (!self.arm[0] || !self.arm[1]).then_some(if self.arm[0] != self.arm[1] {
                    "disagreement"
                } else {
                    "both_held"
                })
            })
            .or_else(|| self.costs.is_empty().then_some("unmeasured"))
    }
}

pub(super) type Cards = BTreeMap<String, Card>;

pub(super) fn previews(g: [&Graph; 2], images: &Compared) -> Result<Cards> {
    let mut out = Cards::new();
    let items = g[0]
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("replica_programs")?;
    for a in items
        .iter()
        .filter(|v| v[0] == "optimize" && v[1] != "summary")
    {
        let id = a[1].as_str().ok_or("replica_id")?;
        let b = row(g[1], "optimize", id)?;
        let x = row(g[0], "resident", id)?;
        let y = row(g[1], "resident", id)?;
        require(
            x[2] == y[2] && x[4] == y[4] && x[5] == y[5] && x[6] == y[6],
            "replica_resident",
        )?;
        let mut c = Card {
            arm: [a[3] == 1, b[3] == 1],
            ..Default::default()
        };
        if x[3].is_null() || y[3].is_null() {
            require(
                x[3] == y[3] && a[4] == "unchanged" && b[4] == "unchanged",
                "replica_no_pairs",
            )?;
            c.blocked = Some("unchanged".into());
        } else {
            let data = samples(g, "resident", id)?;
            c.guard(g, images, "resident", id)?;
            if c.blocked.is_none() {
                c.costs.push((
                    "resident",
                    Cost::evaluate(&data, score::identity(&x[2])?, true)?,
                ));
            }
        }
        let r = score::program(a, b, &x[2], c.reason())?;
        c.program = Some(r);
        require(out.insert(id.into(), c).is_none(), "replica_duplicate")?;
    }
    for h in g {
        require(
            row(h, "optimize", "summary")?[2]["verified_programs"] == out.len() && !out.is_empty(),
            "replica_length",
        )?;
    }
    Ok(out)
}

pub(super) fn trials(g: [&Graph; 2], images: &Compared) -> Result<Cards> {
    let catalog = plan::catalog();
    let mut out = Cards::new();
    let columns = g.map(plan::screen::columns);
    let pending = g
        .into_iter()
        .flat_map(|h| h.pending_batch().ranks)
        .collect::<std::collections::BTreeSet<_>>();
    for (rank, id) in catalog.order.iter().enumerate() {
        if !pending.contains(&rank)
            && !g
                .iter()
                .any(|h| h.trials.contains_key(id) && h.inventory.verified.contains(id))
        {
            continue;
        }
        let mut card = Card::default();
        match (g[0].trials.get(id), g[1].trials.get(id)) {
            (Some(x), Some(y)) => {
                let key = x["subject"].as_str().ok_or("replica_subject")?;
                require(
                    y["subject"] == key
                        && x["test"] == y["test"]
                        && x["profile"]["scope"] == y["profile"]["scope"],
                    "replica_trial",
                )?;
                card.arm = g.map(|h| h.inventory.verified.contains(id));
                let raw = samples(g, "trial", id)?;
                card.guard(g, images, "trial", id)?;
                if card.blocked.is_none() {
                    card.costs
                        .push(("trial", Cost::evaluate(&raw, key.to_owned(), false)?));
                }
            }
            (None, None) => {
                let fixed = columns.each_ref().map(|cols| {
                    cols.get(id.as_str())
                        .filter(|r| plan::screen::skipped(r))
                        .map(|r| (&r[2], &r[8]))
                });
                require(fixed[0] == fixed[1], "replica_schedule")?;
                card.blocked = Some(
                    if fixed[0].is_some() {
                        "fixed_hold"
                    } else {
                        "unmeasured"
                    }
                    .into(),
                );
            }
            _ => return Err("replica_asymmetric".into()),
        }
        out.insert(id.clone(), card);
    }
    Ok(out)
}

pub(super) fn ledger(g: [&Graph; 2], images: &Compared) -> Result<Cards> {
    let mut out = Cards::new();
    for (name, op) in TABLES
        .into_iter()
        .map(|s| (s.0, s.1))
        .chain([("replay_cover", 77)])
    {
        let mut card = Card {
            arm: [true; 2],
            op: Some(op),
            ..Default::default()
        };
        card.guard(g, images, "ledger", name)?;
        for (i, part) in ["train", "holdout"].into_iter().enumerate() {
            let (k, a) = score::binding(g[0], name, i, part)?;
            let (v, b) = score::binding(g[1], name, i, part)?;
            if k != v {
                return Err(format!("replica_work/{name}/{part}").into());
            }
            card.arm[0] &= a;
            card.arm[1] &= b;
            let data = samples(g, name, part)?;
            if card.blocked.is_some() {
                continue;
            }
            if name == "event_program" {
                let paired = score::peer(g, part, &data)?;
                let key = score::identity(&json!([
                    k,
                    score::binding(g[0], "event_windows", i, part)?.0
                ]))?;
                card.costs.push((
                    ["train_128", "holdout_128"][i],
                    Cost::evaluate(&paired, key, false)?,
                ));
            }
            card.costs.push((part, Cost::evaluate(&data, k, true)?));
        }
        for (i, h) in g.iter().enumerate() {
            let decision = &row(h, name, "route")?[2];
            require(
                decision["selected"] == json!(card.arm[i].then_some(op))
                    && decision["dispatch"] == false,
                "replica_decision",
            )?;
        }
        out.insert(name.into(), card);
    }
    out.insert("event_session".into(), session(g, images)?);
    Ok(out)
}

fn session(g: [&Graph; 2], images: &Compared) -> Result<Card> {
    let mut c = Card {
        arm: [true; 2],
        op: Some(145),
        ..Default::default()
    };
    c.guard(g, images, "ledger", "event_session")?;
    for name in ["event_session", "session_split"] {
        let a = row(g[0], name, "scope")?;
        let b = row(g[1], name, "scope")?;
        require(
            a.as_array().is_some_and(|r| r.len() == 14)
                && b.as_array().is_some_and(|r| r.len() == 14)
                && a.as_array().unwrap()[..13] == b.as_array().unwrap()[..13]
                && crate::record::digest(&a[13])
                && crate::record::digest(&b[13]),
            "replica_session_scope",
        )?;
        if a[13] != b[13] {
            c.blocked = Some("session_binary_mismatch".to_owned());
        }
        for (i, h) in g.iter().enumerate() {
            let route = &row(h, name, "route")?[2];
            require(
                route["dispatch"] == false
                    && (route["selected"].is_null() || route["selected"] == 145),
                "replica_session",
            )?;
            c.arm[i] &= route["selected"] == 145;
        }
    }
    if c.blocked.is_some() {
        return Ok(c);
    }
    for (i, part) in ["train", "holdout"].into_iter().enumerate() {
        let wt = samples(g, "event_session", part)?;
        let split = samples(g, "session_split", part)?;
        let stage = samples(g, "event_stage", part)?;
        let snapshot = samples(g, "event_snapshot", part)?;
        for run in 0..2 {
            for j in 0..plan::MIN_PAIRS {
                let x = wt[run][j];
                let y = split[run][j];
                require(
                    x[4..] == y[4..]
                        && x[2..4] == stage[run][j][2..4]
                        && y[2..4] == stage[run][j][4..]
                        && snapshot[run][j][2..4] == stage[run][j][2..4],
                    "replica_session_pairs",
                )?;
            }
        }
        for (series, key, pairs) in [
            ("event_session", part, &wt),
            ("session_split", ["train_split", "holdout_split"][i], &split),
        ] {
            let subject = score::identity(&json!([
                row(g[0], series, "scope")?,
                score::binding(g[0], "event_stage", i, part)?.0,
                score::binding(g[0], "event_snapshot", i, part)?.0
            ]))?;
            c.costs.push((key, Cost::evaluate(pairs, subject, true)?));
        }
    }
    Ok(c)
}
