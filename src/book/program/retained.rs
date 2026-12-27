use super::{Grant, MAX_FRAME, Program};
use crate::Agent;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PIN: [u8; 32] = [42; 32];

fn tag(mode: u8, frame: &[u8], expanded: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update([64, 1, mode])
        .chain_update(PIN)
        .chain_update((frame.len() as u32).to_le_bytes())
        .chain_update(frame)
        .chain_update(expanded.as_bytes())
        .finalize()
        .into()
}

#[test]
fn retained_seals_the_canonical_frame_and_the_entire_ordered_batch() {
    let mut agent = Agent::open(None).unwrap();
    let rev = hex::encode(PIN);
    let writes = json!([3, 2, [], [[2, 11, 0, 20], [5, 11, 19, 3]]]);
    let reads = json!([2, 5, [[4, 0], [65535]]]);
    let frame = serde_json::to_string(&[&writes, &reads]).unwrap();
    let rows = "deposit a11 20\noffer c19 a11 3\n";
    let cycle = "balance a4 c0\nbalance a65535\n";
    let body = format!("{rows}{cycle}{cycle}balance a4 c0\n");
    let sizes = [2, 23, 5, rows.len(), body.len()];
    let input = frame.as_bytes();
    let old = tag(78, input, &body);
    let retained = tag(101, input, &body);
    for (mode, digest) in [(78, old), (101, retained)] {
        let plan = agent
            .request(&json!([64, mode, rev, writes, reads]))
            .unwrap();
        assert_eq!(
            plan,
            json!([64, [mode, 3, rev, hex::encode(digest)], sizes, frame])
        );
    }
    assert!(Program::open(&PIN, &old, input).is_ok());
    assert!(Program::open(&PIN, &retained, input).is_err());
    assert!(Program::open_claims(&PIN, &retained, input).is_err());
    assert!(Program::open_retained(&PIN, &old, input).is_err());
    assert!(Program::open_retained(&[0; 32], &retained, input).is_err());
    let truncated = tag(101, input, &format!("{rows}{cycle}"));
    assert!(Program::open_retained(&PIN, &truncated, input).is_err());
    let noncanonical = [input, b"\n"].concat();
    let padded = tag(101, &noncanonical, &body);
    assert!(Program::open_retained(&PIN, &padded, &noncanonical).is_err());
    assert!(Program::open_retained(&PIN, &retained, &vec![0; MAX_FRAME + 1]).is_err());
    let same = json!([3, 2, [[2, 11, 0, 20]], [[5, 11, 19, 3]]]);
    let different = serde_json::to_vec(&[same, reads]).unwrap();
    assert!(Program::open_retained(&PIN, &retained, &different).is_err());

    let program = Program::open_retained(&PIN, &retained, input).unwrap();
    let pattern = [(4, Some(0)), (65535, None)];
    assert_eq!(program.pattern(), &pattern);
    assert_eq!(program.claims().len(), 0);
    let (text, count, targets, queries) = program.into_batch();
    assert_eq!(text, rows);
    assert_eq!(count, 2);
    assert_eq!(targets, [1u64 << 11]);
    assert_eq!(queries.len(), 5);
    assert!(queries.eq(pattern.into_iter().cycle().take(5)));
}

#[test]
fn declared_period_selects_once_and_ineligible_retained_tags_never_open() {
    let mut agent = Agent::open(None).unwrap();
    let rev = hex::encode(PIN);
    let writes = json!([3, 1, [], [[2, 11, 0, 20]]]);
    let grant: Grant = [5, 11, 11, 0, 0, 0, 0, 20, 20, 1];
    for (n, p, chosen) in [
        (1usize, 1usize, 78),
        (2, 1, 78),
        (3, 1, 101),
        (256, 256, 78),
        (257, 256, 78),
        (258, 256, 101),
        (259, 257, 78),
        (65536, 256, 101),
    ] {
        let reads = json!([2, n, vec![[11]; p]]);
        let mut call = |mode| {
            agent
                .request(&json!([64, mode, rev, writes, reads]))
                .unwrap()
        };
        let legacy = call(78);
        let planned = call(101);
        let review = call(102);
        let prior = call(79);
        assert_eq!(planned[1][0], chosen);
        assert_eq!(planned[2], legacy[2]);
        assert_eq!(planned[3], legacy[3]);
        assert_eq!(review, json!([64, planned[1], planned[2], grant, null]));
        let input = legacy[3].as_str().unwrap().as_bytes();
        let body = format!("deposit a11 20\n{}", "balance a11\n".repeat(n));
        let retained = tag(101, input, &body);
        let native = tag(78, input, &body);
        assert_eq!(legacy[1][3], hex::encode(native));
        assert!(Program::open_retained(&PIN, &native, input).is_err());
        if chosen == 78 {
            assert_eq!(planned, legacy);
            assert_eq!(review, prior);
            assert!(Program::open_retained(&PIN, &retained, input).is_err());
            let check = |mode| json!([64, mode, rev, writes, reads, grant]);
            assert_eq!(
                agent.request(&check(102)).unwrap(),
                agent.request(&check(79)).unwrap()
            );
        } else {
            assert_eq!(planned[1][3], hex::encode(retained));
            let program = Program::open_retained(&PIN, &retained, input).unwrap();
            assert_eq!(program.pattern().len(), p);
            assert_eq!(program.into_batch().3.len(), n);
        }
    }
}

#[test]
fn preview_keeps_read_coverage_write_bounds_and_missing_bits() {
    let mut agent = Agent::open(None).unwrap();
    let rev = hex::encode(PIN);
    let writes = json!([3, 2, [], [[2, 11, 0, 20], [5, 11, 19, 3]]]);
    let reads = json!([2, 5, [[4, 0], [65535]]]);
    let grant: Grant = [37, 4, 65535, 19, 19, 0, 0, 23, 20, 2];
    let compiled = agent
        .request(&json!([64, 101, rev, writes, reads]))
        .unwrap();
    let frame = compiled[3].as_str().unwrap().as_bytes();
    let digest = hex::decode(compiled[1][3].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let program = Program::open_retained(&PIN, &digest, frame).unwrap();
    assert!(program.covers(&grant));
    let request = |mode, scope: Value| json!([64, mode, rev, writes, reads, scope]);
    let review = agent.request(&request(102, Value::Null)).unwrap();
    assert_eq!(review, json!([64, compiled[1], compiled[2], grant, null]));
    assert_eq!(agent.request(&request(102, json!(grant))).unwrap()[4], 0);
    for (index, value) in [(0, 36), (1, 5), (2, 65534), (7, 22), (8, 19), (9, 1)] {
        let mut narrow = grant;
        narrow[index] = value;
        assert!(!program.covers(&narrow));
        let report = agent.request(&request(102, json!(narrow))).unwrap();
        let legacy = agent.request(&request(79, json!(narrow))).unwrap();
        assert_eq!(report[1], compiled[1]);
        assert_eq!(report[3], legacy[3]);
        assert_eq!(report[4], legacy[4]);
        assert_eq!(report[4], 1u64 << index);
    }
    for malformed in [
        json!([]),
        json!([512, 4, 65535, 19, 19, 0, 0, 23, 20, 2]),
        json!([37, 4, 3, 19, 19, 0, 0, 23, 20, 2]),
        json!([37, 4, 65535, 19, 19, 0, 0, 23, 20, false]),
    ] {
        assert_eq!(
            agent.request(&request(102, malformed.clone())).unwrap_err(),
            agent.request(&request(79, malformed)).unwrap_err()
        );
    }
}

#[test]
fn retained_modes_do_not_accept_claims_extra_arguments_or_invalid_programs() {
    let mut agent = Agent::open(None).unwrap();
    let rev = hex::encode(PIN);
    let writes = json!([3, 1, [], [[2, 11, 0, 20]]]);
    let reads = json!([2, 5, [[11], [4, 0]]]);
    let claims = json!([3, 1, [], [[8, 11, 19, 8]]]);
    let ordinary = agent.request(&json!([64, 80, rev, claims, reads])).unwrap();
    let scope = agent.request(&json!([64, 81, rev, claims, reads])).unwrap();
    assert_eq!(ordinary[1][0], 80);
    assert_eq!(scope[1], ordinary[1]);
    for mode in [101, 102] {
        for bad in [
            json!([64, mode, rev, claims, reads]),
            json!([64, mode, rev.to_uppercase(), writes, reads]),
            json!([64, mode, rev, [[2, 11, 0, 20]], reads]),
            json!([64, mode, rev, [3, 2, [], [[2, [65535, 1], 0, 1]]], reads]),
            json!([64, mode, rev, writes, [1, 5, [[11]]]]),
            json!([64, mode, rev, writes, [2, 1, [[11], [4]]]]),
            json!([64, mode, rev, writes, [2, 5, []]]),
            json!([64, mode, rev, writes, [2, 65537, [[11]]]]),
            json!([64, mode, rev, writes, [2, 5, [[4], [11, 65536]]]]),
            json!([64, mode, rev, writes, [2, 3, [[4], [11, null]]]]),
            json!([64, mode, rev, writes, [2, 65536, vec![[0]; 16384]]]),
        ] {
            let mut legacy = bad.clone();
            legacy[1] = if mode == 101 { 78.into() } else { 79.into() };
            assert_eq!(
                agent.request(&bad).unwrap_err(),
                agent.request(&legacy).unwrap_err()
            );
        }
    }
    assert!(
        agent
            .request(&json!([64, 101, rev, writes, reads, null]))
            .is_err()
    );
    assert!(
        agent
            .request(&json!([64, 102, rev, writes, reads, null, null]))
            .is_err()
    );
}
