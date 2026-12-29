use super::{Proof, Result, Run, Value, archive, compare, json, remote, replay_files, require};

pub(super) const OP: u8 = 7;
const FILE: &str = "wtn-zyme/source/src/advance/history.rs";

pub(crate) fn guide(g: &super::Graph) -> Option<Value> {
    let file = g.files.get(FILE)?;
    Some(json!([
        "historical",
        [
            "wtn-zyme-source",
            12,
            OP,
            "main_sha",
            "main_run",
            "check_sha",
            "check_run"
        ],
        "read_remote",
        "no_dispatch",
        "no_promotion",
        [FILE, file.id]
    ]))
}

fn revision(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
}

fn selector(args: &[String]) -> Result<([String; 2], [u64; 2])> {
    let [left, main, right, check] = args else {
        return Err("args".into());
    };
    require(
        left != right && revision(left) && revision(right),
        "revisions",
    )?;
    let id = |s: &str| -> Result<u64> {
        let n = s.parse::<u64>().map_err(|_| "run_id")?;
        require(
            (1..=9_007_199_254_740_991).contains(&n) && n.to_string() == s,
            "run_id",
        )?;
        Ok(n)
    };
    let ids = [id(main)?, id(check)?];
    require(ids[0] != ids[1], "identity")?;
    Ok(([left.clone(), right.clone()], ids))
}

fn refusal(error: &str) -> &'static str {
    match error {
        "windows_model" => "windows_model",
        "pair_proof_source" | "review_proof_source" | "unexpected_review_proof" => "proof_source",
        "pinned_source" => "pinned_source",
        "gate_replay" => "gate_replay",
        "missing_ledger_pairs" | "unexpected_ledger_pairs" => "ledger_pairs",
        "batch" => "batch",
        _ => "replay",
    }
}

struct Side {
    run: Value,
    artifact: Value,
    replay: std::result::Result<Proof, &'static str>,
}

impl Side {
    fn load(run: &Run) -> Result<Self> {
        let repo = remote::files(&run.sha)?;
        let (artifact, files) = archive::load(run)?;
        let replay =
            replay_files(run, artifact.clone(), &files, &repo).map_err(|e| refusal(&e.to_string()));
        Ok(Self {
            run: run.source(),
            artifact,
            replay,
        })
    }

    fn row(&self) -> Value {
        let state = match &self.replay {
            Err(tag) => json!(["refused", tag]),
            Ok(p) => json!(["verified",{
               "targets":p.total,"resolved":p.graph.inventory.verified.len(),
               "minimum":p.need,"selected":p.pending.len(),"stage_rows":p.stage_rows,
               "submitted":p.submitted.len(),"tried":p.graph.trials.len(),
               "selected_tried":p.pending.iter().filter(|id|p.graph.trials.contains_key(*id)).count()
            }]),
        };
        json!([self.run, self.artifact, state])
    }
}

fn review(left: Side, right: Side) -> Result<(Value, bool)> {
    require(left.artifact[0] != right.artifact[0], "identity")?;
    let mut report = json!({"v":1,"scope":"historical","authority":[],"dispatch":false,"eligible":false,
        "sides":[left.row(),right.row()]});
    if let (Ok(a), Ok(b)) = (&left.replay, &right.replay) {
        let decision = compare(a, b)?;
        report["coverage"] = json!({
            "resolved":decision["resolved"],"minimum":decision["minimum"],
            "selected":decision["selected"],"lost":decision["lost"],"missing":decision["missing"],
            "submitted":decision["evidence"]["selected_submitted"]
        });
        let mut hold = decision["hold"].clone();
        hold.as_array_mut().ok_or("hold")?.push(json!("historical"));
        report["hold"] = hold;
        return Ok((report, true));
    }
    report["hold"] = json!(["unverified", "historical"]);
    Ok((report, false))
}

pub(super) fn inspect(args: &[String]) -> Result<bool> {
    let (refs, ids) = selector(args)?;
    remote::ancestry(&refs)?;
    let runs = super::pair(&refs, Some(ids))?;
    require(remote::status(&runs)?["hold"] == json!([]), "status")?;
    let left = Side::load(&runs[0])?;
    let right = Side::load(&runs[1])?;
    let (report, replayed) = review(left, right)?;
    println!("{report}");
    Ok(replayed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advance::tests::proof;
    fn sample(lane: usize, n: usize) -> Side {
        let p = proof(lane, n);
        Side {
            run: p.source.clone(),
            artifact: p.artifact.clone(),
            replay: Ok(p),
        }
    }
    #[test]
    fn guide_bound_to_implementation() {
        let mut graph = super::super::Graph::default();
        graph.repos.insert("wtn-zyme".into(), "a".repeat(40));
        let path = "wtn-zyme/source/src/advance.rs";
        let source = |ch: &str| crate::git::File {
            id: ch.repeat(40),
            text: String::new(),
            bytes: 8,
            lines: 1,
        };
        graph.files.insert(path.into(), source("b"));
        let lookup = |g: &super::super::Graph| g.ask(&json!(["work", "advance", 1536])).unwrap();
        let previous = lookup(&graph);
        assert!(guide(&graph).is_none());
        graph.files.insert(FILE.into(), source("c"));
        let page = lookup(&graph);
        let item = guide(&graph).unwrap();
        assert_eq!(item[1][2], OP);
        assert_eq!(item[5], json!([FILE, "c".repeat(40)]));
        let rows = page[3].as_array().unwrap();
        assert_eq!(rows.last().unwrap(), &item);
        assert_eq!(&rows[..rows.len() - 1], previous[3].as_array().unwrap());
        assert!(serde_json::to_vec(&page).unwrap().len() < 1536);
    }

    #[test]
    fn exact_selectors_only() {
        let valid = ["a".repeat(40), "21".into(), "b".repeat(40), "48".into()];
        let (refs, ids) = selector(&valid).unwrap();
        assert_eq!(refs, [valid[0].clone(), valid[2].clone()]);
        assert_eq!(ids, [21, 48]);
        for (pos, wrong) in [
            (0, "a".repeat(41)),
            (2, "A".repeat(40)),
            (0, "z".repeat(40)),
            (2, valid[0].clone()),
            (3, "048".into()),
            (1, "+21".into()),
            (3, valid[1].clone()),
            (3, "0".into()),
            (1, "9007199254740992".into()),
        ] {
            let mut q = valid.clone();
            q[pos] = wrong;
            assert!(selector(&q).is_err());
        }
        assert!(selector(&valid[..3]).is_err());
    }
    #[test]
    fn only_complete_pairs_expose_coverage_and_never_authorize() {
        for bits in 0..4 {
            let mut a = sample(0, 0);
            let mut b = sample(1, 10);
            if bits & 1 != 0 {
                a.replay = Err(refusal("windows_model"));
            }
            if bits & 2 != 0 {
                b.replay = Err(refusal("local/unpublished"));
            }
            let (report, complete) = review(a, b).unwrap();
            assert_eq!(complete, bits == 0);
            assert_eq!(report["authority"], json!([]));
            assert_eq!(report["dispatch"], false);
            assert_eq!(report["eligible"], false);
            assert!(!report.to_string().contains("unpublished"));
            if bits == 0 {
                assert_eq!(report["coverage"]["resolved"], 10);
                assert_eq!(report["hold"], json!(["historical"]));
            } else {
                assert!(report.get("coverage").is_none());
                assert_eq!(report["hold"], json!(["unverified", "historical"]));
            }
            for lane in 0..2 {
                assert_eq!(
                    report["sides"][lane][2][0],
                    if bits & (1 << lane) == 0 {
                        "verified"
                    } else {
                        "refused"
                    }
                );
            }
        }
        assert!(review(sample(0, 0), sample(0, 9)).is_err());
    }
    #[test]
    fn checked_build_without_measurements_does_not_finish_targets() {
        let (report, ok) = review(sample(0, 0), sample(1, 0)).unwrap();
        assert!(ok);
        assert_eq!(report["coverage"]["resolved"], 0);
        assert_eq!(report["hold"], json!(["minimum", "pending", "historical"]));
    }
}
