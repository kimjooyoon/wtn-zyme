use super::{FILE, Graph, Index, Value, cards::Card, json, plan};
use std::collections::BTreeMap;

const SETS: [&str; 3] = ["trial", "resident", "ledger"];

pub(crate) fn guide(g: &Graph) -> Option<Value> {
    let f = g.files.get(FILE)?;
    Some(json!([
        "same_revision",
        ["work", "replicate"],
        ["wtn-zyme-source", 12, 8],
        FILE,
        f.id
    ]))
}

pub(crate) fn api() -> [Value; 8] {
    [
        json!([
            "work",
            "replicate",
            "two same revision CI runs, aggregate 3 percent, trial, resident preview compiler, ledger read write and replay_cover"
        ]),
        json!([
            "native",
            [12, 8, "5|17?"],
            "replicate main native/check current equal heads",
            "read_remote"
        ]),
        json!([
            "native",
            [
                12,
                8,
                0,
                "dir_A",
                "graph",
                "gate_A",
                "dir_B",
                "gate_B",
                "5|17|[84,id,code_B,reply_B,1?]?"
            ],
            "replicate offline host pins compile exact 71 LF",
            "no_dispatch"
        ]),
        json!([
            "work",
            ["replicate", "reply"],
            "85 offline host run selected preview 76 read page range MCP JSONL evidence pin",
            "no_dispatch"
        ]),
        json!([
            "work",
            ["replicate", "strata"],
            "host-local 31 pairs, cost bounds, independent exclusions, filter for next verification",
            "no_dispatch"
        ]),
        json!([
            "work",
            ["replicate", "read", "phase_counts|phases|phase_runs?"],
            "paired prepared WTN.snapshot 112 125 phase_ranges phase_index train holdout",
            "no_dispatch"
        ]),
        json!([
            "work",
            [
                "replicate",
                "batch",
                "cost",
                "126|127|130|138",
                "train|holdout"
            ],
            "WTN phase_counts p95 ns peak bytes compile once estimate per run, separate from selection",
            "no_dispatch"
        ]),
        json!([
            "work",
            ["replicate", "batch", "window|mixed|stdin?"],
            "phase_counts prepared 126 127 130 identical stdin 138 phase_ingest phase_sweep phase_program phase_batch",
            "no_dispatch"
        ]),
    ]
}

fn compact(k: &str, id: &str, c: &Card) -> Value {
    json!([
        ["work", ["replicate", k, id]],
        c.arm,
        c.reason(),
        c.thousand()
    ])
}

impl Index {
    fn counts(&self, i: usize) -> [Value; 2] {
        let mut by = BTreeMap::new();
        let rows = &self.series[i];
        let mut measured = 0;
        let mut selected = 0;
        let mut different = 0;
        let mut thousand = [0usize; 2];
        for c in rows.values() {
            measured += usize::from(!c.costs.is_empty());
            different += usize::from(c.arm[0] != c.arm[1]);
            if let Some(why) = c.reason() {
                *by.entry(why).or_insert(0usize) += 1;
            } else {
                selected += 1;
                for (j, yes) in c.thousand().into_iter().enumerate() {
                    thousand[j] += usize::from(yes)
                }
            }
        }
        [
            json!([SETS[i], rows.len(), measured, different, selected, thousand]),
            json!(["first_hold", SETS[i], by]),
        ]
    }

    pub(super) fn summary(&self) -> Value {
        let mut out = vec![
            json!(["replicate",self.proof[0],self.proof[2],self.proof[5][0],
                {"authority":[],"dispatch":false,"promote":false,"retry":false}]),
            json!([
                "runs",
                self.proof[3][0],
                self.proof[4][0],
                "pairs_each",
                plan::MIN_PAIRS,
                "max_spread_bp",
                plan::MAX_SPREAD_BP
            ]),
            json!(["set", "tasks", "measured", "disagree", "pass", "1000x_ns_B"]),
        ];
        for i in 0..SETS.len() {
            out.extend(self.counts(i))
        }
        out.push(json!(["work", ["replicate", "source"]]));
        out.push(json!(["work", ["replicate", "images"]]));
        out.push(json!(["work", ["replicate", "limits"]]));
        out.push(json!(["work", ["replicate", "strata"]]));
        if self.has_reads() {
            out.push(json!(["work", ["replicate", "read"]]));
        }
        if self.has_batch() {
            out.push(json!(["work", ["replicate", "batch"]]));
        }
        for (k, series) in SETS.iter().zip(&self.series) {
            for (id, c) in series {
                if c.arm[0] != c.arm[1] || c.reason().is_none() {
                    out.push(compact(k, id, c));
                }
            }
        }
        json!(out)
    }

    fn source(&self) -> Vec<Value> {
        let p = &self.proof;
        let mut rows = vec![
            json!([
                "replication",
                self.epoch,
                "links",
                format!("replication/{}", self.epoch)
            ]),
            json!(["sha", p[0], "graph", p[1], "cpu", p[2]]),
            json!(["origin", p[5][0], "proof", p[6]]),
        ];
        for i in 0..2 {
            let origin = &p[i + 3];
            rows.push(json!([
                i,
                "run_attempt",
                origin[0],
                origin[1],
                "gate",
                origin[2]
            ]));
            rows.push(json!([i, "ledger", origin[3]]));
            if let Some(r) = p[5].get(i + 1) {
                rows.push(json!([i, "artifact", r]))
            }
        }
        rows
    }

    fn detail(&self, i: usize, id: &str, c: &Card) -> Vec<Value> {
        let mut out = vec![
            json!([SETS[i], id, c.arm, c.reason(), c.thousand()]),
            json!([
                "allow",
                c.reason().is_none(),
                "dispatch",
                false,
                "retry",
                false,
                "authority",
                []
            ]),
            json!(["work", ["replicate", "source"]]),
        ];
        if c.inputs != Default::default() {
            out.push(json!([
                "inputs",
                c.inputs.entry(),
                ["work", ["replicate", "images"]]
            ]));
        }
        if id == "event_session" {
            out.push(json!([
                "scope",
                "no_fsync_ack",
                "host_grants_only",
                "require_both"
            ]));
        }
        if let Some(op) = c.op {
            out.push(json!([
                "candidate",
                op,
                "selected",
                c.reason().is_none().then_some(op),
                "before_submission_only"
            ]))
        }
        if let Some(r) = &c.program {
            out.push(json!([
                "arm",
                r[3],
                "source_code_reply_B",
                r[6],
                "pages_repeats",
                r[5]
            ]));
            for j in 0..3 {
                out.push(json!([(["source", "code", "reply"][j]), r[7][j]]))
            }
            out.push(json!([
                "append",
                84,
                id,
                r[6][1],
                r[6][2],
                "stdin_71_lf",
                "stdout_program_lf"
            ]));
            out.push(json!(["work", ["replicate", "reply", id]]));
        }
        if c.costs.is_empty() {
            if i == 0 {
                out.push(json!(["work", ["screen", id]]))
            }
            return out;
        }
        out.push(json!([
            "cost",
            "min",
            "p50",
            "p95",
            "p99",
            "max",
            "spread_bp",
            "min_max_[run,pair0]"
        ]));
        for (part, m) in &c.costs {
            out.push(json!([
                part,
                m.subject,
                m.reason,
                "floor_milli_ns_B",
                m.ratio
            ]));
            for (k, s) in m.bounds.iter().enumerate() {
                out.push(json!([
                    (["ref_ns", "ref_B", "after_ns", "after_B"][k]),
                    s.stats,
                    s.extremes
                ]))
            }
        }
        out
    }
}

impl Index {
    pub(crate) fn decisions(&self, kind: &str, id: Option<&str>) -> Option<Vec<Value>> {
        let i = SETS.iter().position(|&k| k == kind)?;
        if let Some(id) = id {
            return Some(self.detail(i, id, self.series[i].get(id)?));
        }
        let mut out = vec![json!([
            "replicate",
            kind,
            ["work", ["replicate", "source"]],
            "no_dispatch"
        ])];
        out.extend(self.counts(i));
        out.extend(self.series[i].iter().map(|(id, c)| compact(kind, id, c)));
        Some(out)
    }
}

pub(crate) fn query(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let Some(index) = g.replica.as_ref() else {
        if !args.is_empty()
            && !matches!(args, [op, rest @ ..] if op == "read" && super::read::request(rest))
            && !matches!(args, [op, rest @ ..] if op == "batch" && super::batch::request(rest))
        {
            return None;
        }
        let mut out = vec![json!([
            "hold",
            "two_runs_required",
            "dispatch",
            false,
            "authority",
            []
        ])];
        if guide(g).is_some() {
            out.push(json!([
                "read_remote",
                "main+native/check",
                ["wtn-zyme-source", 12, 8, 17]
            ]));
            out.push(json!([
                "host_pins",
                [12, 8, 0, "dir_A", "graph", "gate_A", "dir_B", "gate_B", 17]
            ]))
        }
        return Some(out);
    };
    match args {
        [] => index.summary().as_array().cloned(),
        [op] if op == "source" => Some(index.source()),
        [op] if op == "images" => Some(index.images.rows()),
        [op, tail @ ..] if op == "reply" => super::execute::guide(index, tail),
        [op, rest @ ..] if op == "limits" => index.limits(SETS, rest),
        [op, rest @ ..] if op == "strata" => index.strata(SETS, rest),
        [op, rest @ ..] if op == "read" => index.read(rest),
        [op, rest @ ..] if op == "batch" => index.batch(rest),
        [k, tail @ ..] => {
            let i = SETS.iter().position(|s| *s == k)?;
            let set = &index.series[i];
            match tail {
                [] => Some(set.iter().map(|(id, c)| compact(SETS[i], id, c)).collect()),
                [id] => Some(index.detail(i, id.as_str()?, set.get(id.as_str()?)?)),
                _ => None,
            }
        }
    }
}
