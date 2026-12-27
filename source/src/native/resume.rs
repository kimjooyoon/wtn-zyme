use crate::{Result, Value, hash, json};
use std::{io::Write, path::Path, process::Command};

const MODEL: &[u8] = include_bytes!("../../../proof/ledger/resume.smt2");
const STATES: [u8; 7] = [0, 0, 1, 2, 0, 0, 3];
const NODES: [u64; 7] = [0, 1, 1, 1, 2, 4, 4];
const SCOPES: usize = 32;

fn requests() -> Result<Vec<u8>> {
    let graph = json!([
        "test",
        4,
        [
            ["read", []],
            ["effect", [0]],
            ["read", [1]],
            ["pure", []],
            ["pure", [2, 0]]
        ]
    ]);
    let events = [
        json!([0, "verified"]),
        json!([1, "issued"]),
        json!([1, "committed"]),
        json!([1, "verified"]),
        json!([2, "verified"]),
        json!([4, "verified"]),
    ];
    let mut input = Vec::new();
    let mut send = |op: &str, args: Value| -> Result<()> {
        let frame = json!([52,{"call":"task","args":["run",op,args],"remaining":512,"tokens":256}]);
        serde_json::to_writer(&mut input, &frame)?;
        input.push(b'\n');
        Ok(())
    };
    for end in 0..=events.len() {
        send("resume_cut", json!([graph, &events[..end]]))?;
    }
    let saved = json!([
        "a".repeat(64),
        "b".repeat(64),
        "c".repeat(64),
        "d".repeat(64),
        9
    ]);
    for i in 0..SCOPES {
        let mut current = saved.clone();
        if i & 1 == 0 {
            current[2] = json!("f".repeat(64));
        }
        if i & 16 != 0 {
            current[4] = json!(8);
        }
        let prior = if i & 2 != 0 {
            json!([["read", 7]])
        } else {
            json!([])
        };
        let live = if i & 4 == 0 {
            json!([])
        } else if i & 8 == 0 {
            json!([["write", 7]])
        } else {
            json!([["read", 7]])
        };
        send("resume_reads", json!([saved, current, prior, live]))?;
    }
    Ok(input)
}

fn preview(row: &Value, id: usize) -> Result<(&str, &Value)> {
    let Some([op, page]) = row.as_array().map(Vec::as_slice) else {
        return Err("resume_frame".into());
    };
    if op != 52
        || page["ref"] != id
        || page["n"] != 1
        || !page["next"].is_null()
        || page.get("fault").is_some()
        || page.get("need").is_some()
    {
        return Err("resume_page".into());
    }
    let Some([item]) = page["data"].as_array().map(Vec::as_slice) else {
        return Err("resume_rows".into());
    };
    if item["authority"] != "none" || item["dispatch"] != false {
        return Err("resume_authority".into());
    }
    let Some([status, result]) = item["preview"].as_array().map(Vec::as_slice) else {
        return Err("resume_preview".into());
    };
    Ok((status.as_str().ok_or("resume_status")?, result))
}

struct Observed {
    cuts: [u8; 7],
    reads: [bool; SCOPES],
}

fn observe(rows: &[Value]) -> Result<Observed> {
    if rows.len() != NODES.len() + SCOPES {
        return Err("resume_count".into());
    }
    let (trace, scopes) = rows.split_at(NODES.len());
    let mut cuts = [0; 7];
    for (i, row) in trace.iter().enumerate() {
        let (action, node) = preview(row, i + 1)?;
        if node.as_u64() != Some(NODES[i]) {
            return Err("resume_node".into());
        }
        cuts[i] = match action {
            "next" => 0,
            "hold" => 1,
            "verify" => 2,
            "done" => 3,
            _ => return Err("resume_action".into()),
        };
    }
    let mut reads = [false; SCOPES];
    for (i, row) in scopes.iter().enumerate() {
        let (reason, ids) = preview(row, trace.len() + i + 1)?;
        let expected = match i & 17 {
            1 => "expired",
            17 => "valid",
            _ => "policy",
        };
        if reason != expected {
            return Err("resume_reason".into());
        }
        reads[i] = match ids.as_array().map(Vec::as_slice) {
            Some([]) => false,
            Some([id]) if id.as_u64() == Some(7) => true,
            _ => return Err("resume_ids".into()),
        };
    }
    Ok(Observed { cuts, reads })
}

impl Observed {
    fn obligations(&self) -> Result<Vec<u8>> {
        let mut cases = MODEL.to_vec();
        writeln!(cases, "(assert (or")?;
        for (i, (state, observed)) in STATES.iter().zip(self.cuts).enumerate() {
            let effect = (1..=3).contains(&i);
            writeln!(
                cases,
                "(distinct (action {effect} {state} true) {observed})"
            )?;
        }
        for (i, observed) in self.reads.iter().enumerate() {
            let [matched, prior, live, read] = [1usize, 2, 4, 8].map(|mask| i & mask != 0);
            let now = if i < 16 { 9 } else { 8 };
            writeln!(
                cases,
                "(distinct (restore {matched} {prior} {live} {read} 9 {now}) {observed})"
            )?;
        }
        writeln!(cases, "))\n(check-sat)")?;
        Ok(cases)
    }

    fn evidence(&self, verdicts: &[u8]) -> Result<Value> {
        if verdicts != b"unsat\nunsat\n" {
            return Err("resume_verdicts".into());
        }
        Ok(json!({"model":hash(MODEL),"ops":[860,863],"cuts":self.cuts,
            "scopes":self.reads.len(),"retained":self.reads.iter().filter(|&&kept| kept).count(),
            "dispatch":false,"promote":false}))
    }
}

pub(super) fn verify(bin: &Path) -> Result<Value> {
    let raw = super::session(bin, "0", &requests()?)?;
    let observed = observe(&super::replies(&raw)?)?;
    let cases = observed.obligations()?;
    let out = super::run(Command::new("z3").args(["-T:5", "-in", "-smt2"]), &cases)?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err("resume_solver".into());
    }
    observed.evidence(&out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<Value> {
        let mut previews = vec![
            json!(["next", 0]),
            json!(["hold", 1]),
            json!(["hold", 1]),
            json!(["verify", 1]),
            json!(["next", 2]),
            json!(["next", 4]),
            json!(["done", 4]),
        ];
        for i in 0usize..32 {
            let reason = if i.is_multiple_of(2) {
                "policy"
            } else if i < 16 {
                "expired"
            } else {
                "valid"
            };
            let reads = if i == 31 { vec![7] } else { vec![] };
            previews.push(json!([reason, reads]));
        }
        previews
            .into_iter()
            .enumerate()
            .map(|(i, preview)| {
                let item = json!({"preview":preview,"authority":"none","dispatch":false});
                json!([52,{"ref":i+1,"n":1,"data":[item]}])
            })
            .collect()
    }

    #[test]
    fn frames_cover_all_prefixes_and_scope_bits_in_order() {
        let input = requests().unwrap();
        let frames = super::super::replies(&input).unwrap();
        assert_eq!(frames.len(), 39);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(frame[0], 52);
            assert_eq!(frame[1]["call"], "task");
            assert_eq!(frame[1]["tokens"], 256);
            assert_eq!(frame[1]["remaining"], 512);
            let args = &frame[1]["args"];
            assert_eq!(args[0], "run");
            let payload = &args[2];
            if i < 7 {
                assert_eq!(args[1], "resume_cut");
                assert_eq!(
                    payload[0],
                    json!([
                        "test",
                        4,
                        [
                            ["read", []],
                            ["effect", [0]],
                            ["read", [1]],
                            ["pure", []],
                            ["pure", [2, 0]]
                        ]
                    ])
                );
                let events = json!([
                    [0, "verified"],
                    [1, "issued"],
                    [1, "committed"],
                    [1, "verified"],
                    [2, "verified"],
                    [4, "verified"]
                ]);
                assert_eq!(
                    payload[1].as_array().unwrap(),
                    &events.as_array().unwrap()[..i]
                );
            } else {
                assert_eq!(args[1], "resume_reads");
                let k = i - 7;
                assert_eq!(
                    payload[0],
                    json!([
                        "a".repeat(64),
                        "b".repeat(64),
                        "c".repeat(64),
                        "d".repeat(64),
                        9
                    ])
                );
                let mut current = payload[0].clone();
                if k.is_multiple_of(2) {
                    current[2] = json!("f".repeat(64));
                }
                if k >= 16 {
                    current[4] = json!(8);
                }
                assert_eq!(payload[1], current);
                assert_eq!(
                    payload[2],
                    if k % 4 < 2 {
                        json!([])
                    } else {
                        json!([["read", 7]])
                    }
                );
                let live = match k % 16 {
                    4..=7 => json!([["write", 7]]),
                    12..=15 => json!([["read", 7]]),
                    _ => json!([]),
                };
                assert_eq!(payload[3], live);
            }
        }
    }

    #[test]
    fn model_checks_observations_instead_of_assuming_the_expected_answers() {
        let mut rows = fixture();
        let observed = observe(&rows).unwrap();
        let cases = observed.obligations().unwrap();
        let body = std::str::from_utf8(cases.strip_prefix(MODEL).unwrap()).unwrap();
        assert_eq!(body.matches("(distinct (action ").count(), 7);
        assert_eq!(body.matches("(distinct (restore ").count(), 32);
        assert!(body.contains("(distinct (action true 1 true) 1)"));
        assert!(body.contains("(distinct (restore true true true true 9 9) false)"));
        assert!(body.contains("(distinct (restore true true true true 9 8) true)"));
        assert!(body.ends_with("))\n(check-sat)\n"));
        rows[2][1]["data"][0]["preview"][0] = json!("next");
        rows[22][1]["data"][0]["preview"][1] = json!([7]);
        rows[38][1]["data"][0]["preview"][1] = json!([]);
        let changed = String::from_utf8(observe(&rows).unwrap().obligations().unwrap()).unwrap();
        assert!(changed.contains("(distinct (action true 1 true) 0)"));
        assert!(changed.contains("(distinct (restore true true true true 9 9) true)"));
        assert!(changed.contains("(distinct (restore true true true true 9 8) false)"));
    }

    #[test]
    fn malformed_and_partial_results_never_reach_the_solver() {
        let mut rows = fixture();
        assert!(observe(&rows[..38]).is_err());
        rows.swap(1, 2);
        assert!(observe(&rows).is_err());
        rows.swap(1, 2);
        for (path, bad) in [
            ("/0/0", json!(63)),
            ("/0/1/n", json!(2)),
            ("/0/1/data", json!([])),
            ("/2/1/data/0/authority", json!("host")),
            ("/2/1/data/0/dispatch", json!(true)),
            ("/2/1/data/0/preview", json!(["retry", 1])),
            ("/2/1/data/0/preview", json!(["hold", "1"])),
            ("/6/1/data/0/preview", json!(["done", 2])),
            ("/7/1/data/0/preview", json!(["policy", [], false])),
            ("/22/1/data/0/preview", json!(["valid", []])),
            ("/38/1/data/0/preview", json!(["valid", [7, 7]])),
            ("/38/1/data/0/preview", json!(["valid", ["7"]])),
        ] {
            let mut copy = Value::Array(rows.clone());
            *copy.pointer_mut(path).unwrap() = bad;
            assert!(observe(copy.as_array().unwrap()).is_err(), "{path}");
        }
        for key in ["next", "fault", "need"] {
            let mut copy = rows.clone();
            copy[0][1][key] = json!(1);
            assert!(observe(&copy).is_err(), "{key}");
        }
        rows.push(rows[0].clone());
        assert!(observe(&rows).is_err());
    }

    #[test]
    fn exact_double_unsat_preserves_the_checkpoint_contract() {
        let observed = observe(&fixture()).unwrap();
        assert_eq!(
            observed.evidence(b"unsat\nunsat\n").unwrap(),
            json!({"model":hash(MODEL),"ops":[860,863],"cuts":[0,1,1,2,0,0,3],
                   "scopes":32,"retained":1,"dispatch":false,"promote":false})
        );
        for verdict in [
            "",
            "unsat\n",
            "sat\nunsat\n",
            "unsat\nsat\n",
            "unsat\nunknown\n",
            "timeout\n",
            "unsat\nunsat\nunsat\n",
        ] {
            assert!(observed.evidence(verdict.as_bytes()).is_err());
        }
    }
}
