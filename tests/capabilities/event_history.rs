use super::*;
include!("event_resume.rs");
use sha2::{Digest, Sha256};
use wtn_zyme::book::{
    fused::history::{History, OUTPUT, Projection, WIRE},
    fused::recovery::MAX,
    phase,
};

struct Counter(usize, usize);
impl Projection for Counter {
    fn apply(&mut self, at: u64, raw: &str) -> Result<(), wtn_zyme::Fault> {
        assert_eq!(at as usize, self.0);
        self.0 += raw.len();
        Ok(())
    }
    fn project(&mut self, q: &phase::Plan<'_>) -> Result<Vec<u8>, wtn_zyme::Fault> {
        self.1 += 1;
        Ok(vec![q.shape()[0] as u8])
    }
}

fn vector(a: &mut Agent, src: &Value, seed: &[u8]) -> (Value, Vec<u8>) {
    let mut q = src.clone();
    q[2] = json!(seed.len());
    q[4][2] = json!(hex::encode(Sha256::digest(seed)));
    let ticket = a.request(&q).unwrap();
    let tag = hex::decode(ticket[3][2][0][3].as_str().unwrap()).unwrap();
    let bytes = a
        .prepare_commit(&q[4])
        .unwrap()
        .release(&tag.try_into().unwrap(), usize::MAX)
        .unwrap();
    (
        ticket,
        bytes[4 + u16::from_le_bytes([bytes[2], bytes[3]]) as usize..].to_vec(),
    )
}

#[test]
fn history_graph_names_original_seals_receipts_and_host_scope() {
    let mut a = fresh();
    let shown = all(&mut a, json!(["show", "event_history"]));
    let spec = &shown[1];
    let host = all(&mut a, json!(["show", spec["host"]]));
    assert_eq!(host[1]["read_only"], true);
    assert_eq!(host[1]["ack"], false);
    assert_eq!(host[1]["retry"], false);
    let costs = all(&mut a, json!(["show", spec["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "event_history"]));
    let q = &shown[2]["example"];
    let result = a.request(q).unwrap();
    assert_eq!(result[2], q[2][2]);
    assert_eq!(result[3], json!([1, 3, 7, [0, 2], 25]));
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let saved = &abi["matched"]["event_history"];
    assert_eq!(saved["compile"], spec["wire"]);
    assert_eq!(saved["host"], host[1]);
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
}

#[test]
fn phase_pack_history_interns_equal_maps_and_rejects_a_changed_selector() {
    let mut a = fresh();
    let mut req = all(&mut a, json!(["show", "event_recovery"]))[2]["example"].clone();
    req[4][7] = json!([123, [3, 3, 1, 1, 0, 0]]);
    let mut log = Vec::new();
    let mut list = vec![];
    for _ in 0..3 {
        let (ticket, bytes) = vector(&mut a, &req, &log);
        log.extend(bytes);
        list.push(ticket);
    }
    let group = a.request(&json!([64, 117, list])).unwrap();
    let grant = hex::decode(group[2].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let head = Sha256::digest(&log).into();
    let mask = &req[4][6];
    let row = json!([mask, [[3, -2, 2, 2], [0, 0, 1, 2]]]);
    let direct = a.request(&json!([64, 120, group, row, 1024])).unwrap();
    let inferred = json!([mask, req[4][7]]);
    let mixed = a
        .request(&json!([64, 120, group, [row, inferred, row], 1024]))
        .unwrap();
    assert_eq!(mixed, direct);
    let chosen = a
        .request(&json!([64, 121, group, inferred, [0, -1], 1024]))
        .unwrap();
    assert_eq!(
        chosen,
        a.request(&json!([64, 121, group, row, [0, -1], 1024]))
            .unwrap()
    );
    let reordered = json!([mask, [123, [3, 1, 3, 1, 0, 0]]]);
    let wrong = a
        .request(&json!([64, 120, group, reordered, 1024]))
        .unwrap();
    for reply in [mixed, wrong] {
        let bytes = hex::decode(reply[4].as_str().unwrap()).unwrap();
        let history = History::open(&bytes, &grant).unwrap();
        let answer = history.collect(
            log.as_slice(),
            log.len() as u64,
            &head,
            3,
            &mut Counter(0, 0),
        );
        if reply == direct {
            assert_eq!(answer.unwrap(), vec![6, 6, 6]);
        } else {
            assert_eq!(answer.unwrap_err(), (31, 0));
        }
    }
}

#[test]
fn approved_projection_is_bound_to_bytes_order_and_whole_head() {
    let mut a = fresh();
    let request = all(&mut a, json!(["show", "event_recovery"]))[2]["example"].clone();
    let original = json!([request[4][6], request[4][7]]);
    let mut log = b"day\n".to_vec();
    let (first, raw) = vector(&mut a, &request, &log);
    log.extend(raw);
    log.extend(b"day\n");
    let mut different = request.clone();
    different[4][6] = json!(2);
    different[4][7] = json!([[5, 0, 1, 2]]);
    let (other, raw) = vector(&mut a, &different, &log);
    log.extend(raw);
    log.extend(b"day\n");
    let ticket = a.request(&json!([64, 117, [first, other]])).unwrap();
    let key: [u8; 32] = hex::decode(ticket[2].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let rows = json!([original, [2, [[5, 0, 1, 2]]]]);
    let compile =
        |agent: &mut Agent, r: &Value, cap: usize| agent.request(&json!([64, 120, ticket, r, cap]));
    let exact = compile(&mut a, &rows, 92).unwrap();
    assert_eq!(exact[3], json!([2, 5, 7, [0, 5], 46]));
    assert!(compile(&mut a, &rows, 91).unwrap()[4].is_null());
    let head = Sha256::digest(&log).into();
    for sel in [
        rows.clone(),
        original,
        json!([[1, [[0, 1, 3, 1]]], rows[1]]),
    ] {
        let v = compile(&mut a, &sel, WIRE * 2).unwrap();
        let frame = hex::decode(v[4].as_str().unwrap()).unwrap();
        let history = History::open(&frame, &key).unwrap();
        let mut counter = Counter(0, 0);
        let view = history.collect(log.as_slice(), log.len() as u64, &head, 2, &mut counter);
        if sel == rows {
            assert_eq!(view.unwrap(), vec![3, 2]);
            assert_eq!((counter.0, counter.1), (log.len(), 2));
            for (rev, cap) in [([0; 32], 2), (head, 1), (head, OUTPUT + 1)] {
                assert!(
                    history
                        .collect(
                            log.as_slice(),
                            log.len() as u64,
                            &rev,
                            cap,
                            &mut Counter(0, 0)
                        )
                        .is_err()
                );
            }
        } else {
            assert_eq!(view, Err((31, 0)));
        }
    }
    for invalid in [
        json!([]),
        json!([rows[0]]),
        json!([8, [[0, 1, 3, 1]]]),
        json!([7, []]),
    ] {
        assert!(compile(&mut a, &invalid, WIRE * 2).is_err());
    }
}

#[test]
fn common_selector_runs_in_constant_input_context_per_cut() {
    let mut a = fresh();
    let request = all(&mut a, json!(["show", "event_recovery"]))[2]["example"].clone();
    let mut log = vec![];
    let mut tickets = vec![];
    for _ in 0..MAX {
        let (ticket, raw) = vector(&mut a, &request, &log);
        log.extend(raw);
        tickets.push(ticket);
    }
    let ticket = a.request(&json!([64, 117, tickets])).unwrap();
    let s = json!([request[4][6], request[4][7]]);
    let out = a.request(&json!([64, 120, ticket, s, 2 * WIRE])).unwrap();
    assert_eq!(
        out,
        a.request(&json!([64, 120, ticket, vec![&s; MAX], 2 * WIRE]))
            .unwrap()
    );
    let key = hex::decode(out[2].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let frame = hex::decode(out[4].as_str().unwrap()).unwrap();
    assert_eq!(frame.len(), 15 + 10 * MAX);
    let h = History::open(&frame, &key).unwrap();
    let mut c = Counter(0, 0);
    let bytes = h
        .collect(
            log.as_slice(),
            log.len() as u64,
            &Sha256::digest(&log).into(),
            MAX,
            &mut c,
        )
        .unwrap();
    assert_eq!(bytes, vec![3; MAX]);
    assert_eq!((c.0, c.1), (log.len(), MAX));
    for (indices, layout) in [
        (vec![-1], 1),
        ((250..850).collect::<Vec<_>>(), 2),
        ((0..1024).step_by(2).collect::<Vec<_>>(), 0),
    ] {
        let mut ask = json!([64, 121, ticket, s, indices, 0]);
        let check = a.request(&ask).unwrap();
        assert_eq!(check[3][1], indices.len());
        assert_eq!(check[3][5], layout);
        let budget = check[3][7].as_u64().unwrap() * 2;
        ask[5] = json!(budget - 1);
        assert_eq!(a.request(&ask).unwrap(), check);
        ask[5] = json!(budget);
        let answer = a.request(&ask).unwrap();
        let raw = hex::decode(answer[4].as_str().unwrap()).unwrap();
        let mut header = json!([64, 122, ticket[2], MAX, indices, 0]);
        let summary = a.request(&header).unwrap();
        assert!(summary[4].is_null());
        assert_eq!(summary[2], answer[2]);
        let pick = hex::decode(answer[2].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let h = History::open_pick(&raw, &pick).unwrap();
        use wtn_zyme::book::fused::history::pick::release;
        let budget = summary[3][4].as_u64().unwrap() as usize;
        assert!(release(&header, &pick, budget - 1).is_err());
        assert!(release(&header, &key, budget).is_err());
        let mut prefix = release(&header, &pick, budget).unwrap();
        header[5] = json!(2 * budget);
        assert_eq!(a.request(&header).unwrap()[4], hex::encode(&prefix));
        assert!(release(&header, &pick, budget).is_err());
        prefix.extend_from_slice(&frame);
        assert_eq!(prefix, raw);
        assert!(budget <= 164);
        assert!(History::open(&raw, &key).is_err());
        assert!(History::open_pick(&frame, &pick).is_err());
        assert!(History::open_pick(&raw, &key).is_err());
        struct Reads(Counter, usize);
        impl Projection for Reads {
            fn apply(&mut self, at: u64, line: &str) -> Result<(), wtn_zyme::Fault> {
                self.0.apply(at, line)
            }
            fn project(&mut self, q: &phase::Plan<'_>) -> Result<Vec<u8>, wtn_zyme::Fault> {
                self.0.project(q)
            }
            fn skip(&mut self, _: &phase::Plan<'_>) -> Result<(), wtn_zyme::Fault> {
                self.1 += 1;
                Ok(())
            }
        }
        let mut meter = Reads(Counter(0, 0), 0);
        let part = h
            .collect(
                log.as_slice(),
                log.len() as u64,
                &Sha256::digest(&log).into(),
                indices.len(),
                &mut meter,
            )
            .unwrap();
        let Reads(Counter(total, kept), skips) = meter;
        assert_eq!(
            (total, kept, skips),
            (log.len(), indices.len(), MAX - indices.len())
        );
        assert_eq!(part, vec![3; indices.len()]);
    }
}

#[test]
fn typed_subset_is_replayable_from_the_graph_and_agrees_with_the_host_contract() {
    let mut agent = fresh();
    let plan = all(&mut agent, json!([1, "wtn-zyme#event_pick"]));
    let host = all(&mut agent, json!([1, plan[1]["host"]]));
    let costs = all(&mut agent, json!([1, plan[1]["costs"]]));
    let protocol: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &protocol["matched"]["event_pick"];
    assert_eq!(spec["host"], host[1]);
    assert_eq!(spec["limits"], host[2]);
    assert_eq!(spec["compile"], plan[1]["wire"]);
    assert_eq!(spec["output"], plan[1]["out"]);
    assert_eq!(spec["costs"], costs[1]);
    assert_eq!(spec["indices"], plan[1]["indices"]);
    let prefix = all(&mut agent, json!([1, plan[1]["prefix"]]));
    assert_eq!(spec["prefix"], prefix[1]);
    assert_eq!(spec["layout"], prefix[2]["layout"]);
    assert_eq!(spec["choose"], prefix[2]["choose"]);
    assert_eq!(
        prefix[2]["join"],
        json!(["binary_prefix", "stored_120_frame"])
    );
    let short = agent.request(&prefix[2]["example"]).unwrap();
    assert!(
        protocol["argv"]
            .as_array()
            .unwrap()
            .contains(&host[1]["argv"])
    );
    let mut q = plan[2]["example"].clone();
    let reply = agent.request(&q).unwrap();
    assert_eq!(reply[3], json!([1, 1, 3, 7, [0, 2], 0, 1, 62]));
    assert_ne!(reply[2], q[2][2]);
    assert_eq!(reply[2], short[2]);
    q[4] = json!([0]);
    assert_eq!(agent.request(&q).unwrap(), reply);
    for bad in [
        json!([]),
        json!([0, 0]),
        json!([0, -1]),
        json!([-2]),
        json!([1]),
        json!([null]),
        json!([true]),
        json!([0.0]),
        json!(0),
        json!(["-1"]),
    ] {
        q[4] = bad;
        assert!(agent.request(&q).is_err());
    }
    assert_eq!(host[1]["ack"], false);
    assert_eq!(host[1]["read_only"], true);
    for obj in [&plan[1], &host[1], &costs[1]] {
        assert_eq!(obj["dispatch"], false);
    }
}

#[test]
fn raw_prefix_requires_an_exact_host_grant_and_budget_before_any_output() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut a = fresh();
    let plan = all(&mut a, json!([1, "event_pick"]))[2]["example"].clone();
    let prefix = all(&mut a, json!([1, "event_pick_prefix"]))[2]["example"].clone();
    let full = a.request(&plan).unwrap();
    let retained = a.request(&json!([64, 120, plan[2], plan[3], 512])).unwrap();
    let expected = full[2].as_str().unwrap();
    let raw = |tag: &str, cap: usize, msg: &Value| {
        let mut proc = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .args(["64", "122", tag, &cap.to_string()])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(msg).unwrap())
            .unwrap();
        proc.wait_with_output().unwrap()
    };
    let mut reply = raw(expected, 37, &prefix);
    assert!(reply.status.success());
    assert_eq!(reply.stdout.len(), 37);
    reply
        .stdout
        .extend(hex::decode(retained[4].as_str().unwrap()).unwrap());
    assert_eq!(hex::encode(reply.stdout), full[4]);
    let mut alternate = prefix.clone();
    alternate[3] = json!(2);
    let mut hex = prefix.clone();
    hex[5] = json!(1024);
    for bad in [
        raw(expected, 36, &prefix),
        raw(expected, 37, &alternate),
        raw(expected, 37, &hex),
        raw(expected, 37, &plan),
        raw(retained[2].as_str().unwrap(), 37, &prefix),
    ] {
        assert!(!bad.status.success());
        assert!(bad.stdout.is_empty());
    }
}
