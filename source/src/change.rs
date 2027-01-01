use crate::{Graph, Result, Value, git, json, push, span};
use std::{env, path::Path};

pub(crate) const MODEL: (&str, &[u8]) = (
    "proof/ledger/push_range.smt2",
    include_bytes!("../../proof/ledger/push_range.smt2"),
);
pub(crate) const FILE: &str = "wtn-zyme/src/actions/span.rs";

pub(crate) fn validate(v: &Value, head: &str) -> Option<Value> {
    let [edges, seal] = v.as_array()?.as_slice() else {
        return None;
    };
    let bounds = json!([seal[2], head]);
    let reply = span::select(&bounds, edges)?;
    (reply == *seal).then_some(reply)
}

pub(crate) fn binding(g: &Value) -> Result<Option<Value>> {
    let current = g["files"].get(FILE).is_some();
    match (g.get("push"), current) {
        (None, false) => Ok(None),
        (None, true) => Ok(Some(Value::Null)),
        (Some(v), true) => Ok(Some(
            validate(v, g["repo"]["wtn-zyme"][0].as_str().ok_or("push_head")?)
                .ok_or("push_graph")?,
        )),
        _ => Err("push_version".into()),
    }
}

impl Graph {
    pub(crate) fn compare_push(&mut self, root: &Path, base: Option<&str>) -> Result<()> {
        let proof = base.and_then(|s| {
            let head = self.repos.get("wtn-zyme")?;
            if !self.files.contains_key(FILE) {
                return None;
            }
            push::capture(root, s, head)
        });
        let from = proof
            .as_ref()
            .and_then(|row| row[1][2].as_str())
            .unwrap_or("HEAD^");
        self.compare(root, from)?;
        self.push = proof;
        Ok(())
    }

    pub(crate) fn push_rows(&self, i: Option<&Value>) -> Option<Vec<Value>> {
        if let Some(p) = &self.push {
            if let Some(i) = i {
                let j = usize::try_from(i.as_u64()?).ok()?;
                let edge = p[0].get(j)?;
                return Some(vec![json!([p[1][5], j, edge])]);
            }
            return Some(vec![
                p[1].clone(),
                json!(["files", self.changed.len(), ["changed", ""]]),
                json!(["work", "original"]),
                json!(["links", "wtn-zyme#push_range"]),
            ]);
        }
        i.is_none().then(|| {
            vec![
                json!(["hold", "unverified", "push_range"]),
                json!(["files", self.changed.len(), ["changed", ""]]),
            ]
        })
    }
}

pub(crate) fn before(root: &Path) -> Result<Option<String>> {
    if git::name(root)? != "wtn-zyme" {
        return Ok(None);
    }
    Ok(env::var("ZYME_BEFORE").ok())
}

pub(crate) fn api() -> impl IntoIterator<Item = Value> {
    use crate::relations::projection::gate;
    [
        json!([
            "native",
            [12, 9, "before_main", "before_check"],
            "replicate preflight planned push_range exact baseline local refs only"
        ]),
        json!([
            "native",
            [12, 9, "graph_A", "sha256_A", "graph_B", "sha256_B"],
            "replicate digest mismatch push_range review offline no waiver",
            [12, 8]
        ]),
        json!([
            "lookup",
            "commit_effects",
            ["find", ["show", "wtn-zyme#commit_effects"]],
            "64 147 WTN before commit grant minimum frame bytes only no dispatch"
        ]),
        json!([
            "lookup",
            "commit_stage",
            ["find", ["show", "wtn-zyme#commit_stage"]],
            "64 148 WTN one compilation independent grant recovery acknowledgement before frame release no dispatch"
        ]),
        json!([
            "lookup",
            "commit_forecast",
            ["find", ["show", "wtn-zyme#commit_forecast"]],
            "149 WTN preview approved statement reply without storage"
        ]),
        json!([
            "lookup",
            "forecast_match",
            ["find", ["show", "wtn-zyme#forecast_match"]],
            "64 149 compare observed reply bytes and post revision no settlement inference"
        ]),
        json!([
            "lookup",
            "forecast_record",
            ["find", ["show", "wtn-zyme#forecast_record"]],
            "151 save a binary bound prediction before WTN submission"
        ]),
        json!([
            "lookup",
            "forecast_pin",
            ["find", ["show", "wtn-zyme#forecast_pin"]],
            "64 151 pin ordered same evaluator recovery records"
        ]),
        json!([
            "lookup",
            "forecast_reconcile",
            ["find", ["show", "wtn-zyme#forecast_reconcile"]],
            "150 read historical WTN replies after interruption without retry"
        ]),
        json!([
            "lookup",
            "forecast_limits",
            ["find", ["show", "wtn-zyme#forecast_limits"]],
            "64 152 compile contiguous WTN prediction scope without authorization"
        ]),
        json!([
            "lookup",
            "forecast_chain",
            ["find", ["show", "wtn-zyme#forecast_chain"]],
            "152 simulate approved WTN batches once and save the ordered records"
        ]),
        json!([
            "lookup",
            "forecast_range",
            ["find", ["show", "wtn-zyme#forecast_range"]],
            "64 153 locate a byte range of receipts and views bound to one head"
        ]),
        json!([
            "lookup",
            "forecast_replies",
            ["find", ["show", "wtn-zyme#forecast_replies"]],
            "153 reconstruct lost WTN replies after verifying every ordered record"
        ]),
        json!([
            "lookup",
            "commit_order",
            ["find", ["show", "wtn-zyme#commit_order"]],
            "64 154 bind the forecast transcript to every proposed ordered write"
        ]),
        json!([
            "lookup",
            "wtn_commit_order",
            ["find", ["show", "wtn-zyme#wtn_commit_order"]],
            "154 host approval required per-commit durability stop on first uncertainty"
        ]),
        json!([
            "lookup",
            "observed_order",
            ["find", ["show", "wtn-zyme#observed_order"]],
            "64 155 verify the supplied reply prefix before an independent read"
        ]),
        gate(
            "checkpoint.program",
            "pq_ir",
            "WTN counter and time programs without signature or authority checks",
        ),
        gate(
            "checkpoint.advance",
            "pq_advance",
            "filter counters only before pq-floor advance",
        ),
        gate(
            "checkpoint.observe",
            "pq_window",
            "filter expiry only before pq-observe",
        ),
        gate("checkpoint.cutover", "pq_cutover", "inventory_only"),
        gate(
            "checkpoint.handover",
            "pq_handover",
            "reported_fields_only_no_authority",
        ),
        gate("checkpoint.floor_program", "pq_floor_ir", "predicate_only"),
        gate("checkpoint.floor", "pq_floor", "no_write_or_authority"),
        gate(
            "checkpoint.floor_trace",
            "pq_floor_trace",
            "serial_lost_ack_hold",
        ),
        json!([
            "lookup",
            "reward.review_revision",
            ["find", ["show", "wtn-zyme#reward.review_revision"]],
            [
                "task",
                ["run", "review_step", ["read", [1, 2, 3], [1, 2, 1]]]
            ],
            ["hold", "revision"]
        ]),
        json!([
            "lookup",
            "reward.review_program",
            ["find", ["show", "wtn-zyme#reward.review_program"]],
            ["task", ["run", "review_ir", [1]]],
            "synthetic_no_authority"
        ]),
        json!([
            "lookup",
            "reward.review_batch",
            ["find", ["show", "wtn-zyme#reward.review_batch"]],
            ["task", ["run", "review_batch", [[[0,1,2,3,1,2,1],[2,1,2,4,1,2,4]]]]],
            {"values":[0,5],"fused":true,"retry":false}
        ]),
        json!([
            "lookup",
            "reward.discovery_program",
            ["find", ["show", "wtn-zyme#reward.discovery_program"]],
            ["task", ["run", "discovery_ir", [1]]],
            "synthetic_no_authority"
        ]),
        json!([
            "lookup",
            "reward.discovery_check",
            ["find", ["show", "wtn-zyme#reward.discovery_check"]],
            ["task", ["run", "discovery_check", [[1,2,3,4,7,7],31,[5,106,106,1,106],[]]]],
            {"decision":"would_record","gross":106,"fee":6,"net":100,"scope":"synthetic","retry":false}
        ]),
        json!([
            "lookup",
            "reward.evidence_program",
            ["find", ["show", "wtn-zyme#reward.evidence_program"]],
            ["task", ["run", "pair_ir", [1]]],
            "synthetic_no_authority"
        ]),
        json!([
            "lookup",
            "reward.evidence_pair",
            ["find", ["show", "wtn-zyme#reward.evidence_pair"]],
            [
                "task",
                [
                    "run",
                    "discovery_pair",
                    [
                        [1, 2, 3],
                        [5, 4, 6, 7, 8, 9, 10, 11],
                        [5, 3, 6, 7, 8, 12, 10, 13]
                    ]
                ]
            ],
            ["apart", "same", "overlap", []]
        ]),
        json!([
            "lookup",
            "reward.discovery_basis",
            ["find", ["show", "wtn-zyme#reward.discovery_basis"]],
            ["preview", ["discovery_basis", null]],
            "retain synthetic host order independently for discovery_replay, no authority"
        ]),
        json!([
            "lookup",
            "reward.discovery_replay",
            ["find", ["show", "wtn-zyme#reward.discovery_replay"]],
            ["preview", ["discovery_replay", null]],
            "basis order, hold before prior, seen by need or event, no authority"
        ]),
        json!([
            "lookup",
            "reward.discovery_order",
            ["find", ["show", "wtn-zyme#reward.discovery_order"]],
            [
                "task",
                [
                    "run",
                    "discovery_order",
                    [
                        [5, 106, 106, 1, 106],
                        [],
                        [
                            [1, 2, 3, 4, 7, 7, 31],
                            [1, 8, 3, 4, 7, 7, 31],
                            [8, 9, 6, 4, 7, 7, 31]
                        ]
                    ]
                ]
            ],
            ["synthetic", "312", 106, 6, 100, false]
        ]),
        json!([
            "review_projection_costs",
            ["wtn-zyme-source", 12, 11, "main0|check1", "sha", "run"],
            ["wtn-zyme-source", 12, 11, "-"],
            "stdin_local_only_no_promotion",
            ["wtn-zyme-source", 12, 11, "pair"],
            "github_verified_two_runs_prepared_read_only",
            ["wtn-zyme-source", 12, 11, "pair", "report_sha256"],
            ["wtn-zyme-source", 12, 11, "order"],
            ["wtn-zyme-source", 12, 11, "order", "report_sha256"]
        ]),
        json!([
            "ranked_vectors",
            [
                "wtn-zyme-source",
                13,
                156,
                "checkpoint_directory",
                "ci/vectors.jsonl"
            ],
            "pinned_rank_order_and_arity_no_authority"
        ]),
        json!([
            "order_review",
            ["wtn-zyme-source", 12, 10],
            "read_remote",
            "prepared_only",
            "no_dispatch"
        ]),
    ]
}

fn report(pins: [&str; 2], [a, b]: [&Value; 2]) -> Result<(bool, Value)> {
    let same = pins[0] == pins[1] && a == b;
    let span = |doc: &Value| {
        let seal = &doc["push"][1];
        json!([seal[2], seal[4], doc["before"].as_object().map(|m| m.len())])
    };
    let left = a.as_object().ok_or("graph")?;
    let right = b.as_object().ok_or("graph")?;
    let fields: Vec<_> = left
        .keys()
        .chain(right.keys().filter(|k| !left.contains_key(*k)))
        .filter(|k| left.get(*k) != right.get(*k))
        .map(String::as_str)
        .collect();
    let class = if same {
        "same_graph"
    } else if a["repo"]["wtn-zyme"][0] != b["repo"]["wtn-zyme"][0] {
        "revision"
    } else if fields.is_empty() {
        "encoding"
    } else if fields.contains(&"push")
        && fields
            .iter()
            .all(|k| matches!(*k, "push" | "before" | "review"))
        && a["push"][1][2].is_string()
        && b["push"][1][2].is_string()
        && a["push"][1][2] != b["push"][1][2]
    {
        "push_range"
    } else {
        "graph_content"
    };
    let next = if same {
        json!([12, 8])
    } else {
        json!(["hold", class])
    };
    Ok((
        same,
        json!({"graph":pins,"class":class,"diff":fields,
        "base_depth_files":[span(a),span(b)],"next":next,
        "eligible":false,"dispatch":false,"authority":[]}),
    ))
}

pub(crate) fn alignment(args: &[String]) -> Result<(bool, Value)> {
    match args {
        [a, b] if span::revision(a) && span::revision(b) => {
            let same = a == b;
            Ok((
                same,
                json!({"before":[a,b],"same_base":same,"scope":"planned_push_only",
                "eligible":false,"dispatch":false,"authority":[]}),
            ))
        }
        [a, pa, b, pb] => {
            let left = crate::replay::document(Path::new(a), pa)?;
            let right = crate::replay::document(Path::new(b), pb)?;
            report([pa, pb], [&left, &right])
        }
        _ => Err("args".into()),
    }
}

#[cfg(test)]
mod tests;
