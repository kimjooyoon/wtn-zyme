use super::*;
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
        a.request(&json!([64, 120, ticket, vec![s; MAX], 2 * WIRE]))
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
}
