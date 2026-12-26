use super::{frame, opening, sha, tag};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

type R<T> = Result<T, (u32, usize)>;
include!("glue.rs");
#[path = "purchase.rs"]
mod purchase;
use purchase::{Approval, Evidence, execute};

const SOURCE: &str = "0000000000000000000000000000000000000001";
const RESPONSE: &[u8] = &[0, 1, 2, 127, 128, 254, 255, 10];
const DUPLICATE: &[u8] = b"duplicate";

struct Sample {
    mode: u64,
    index: usize,
    orders: u64,
    reply: u64,
    sequence: Option<Evidence>,
    scope: String,
    chosen: u64,
}

struct Trials {
    record: Value,
    samples: Vec<Sample>,
}

fn rpc(steps: u64, action: u64) -> Vec<u8> {
    vec![0x80, 0, (steps - 1) as u8, action as u8, 0xff]
}

fn entry(steps: u64, action: u64, request: &[u8], index: usize) -> Sample {
    let wire = frame(opening(), steps, action);
    let receipt = json!({"pair":[sha(request),sha(&wire),sha(RESPONSE),hex::encode(&opening()[76..108])],"size":[0,0,0,wire.len(),RESPONSE.len()]});
    let e = Evidence::read(&receipt, &json!([17, steps, action]), &json!(SOURCE)).unwrap();
    Sample {
        mode: 25,
        index,
        orders: 17,
        reply: RESPONSE.len() as u64,
        sequence: Some(e),
        scope: sha(request),
        chosen: if action == 1 { 13 } else { 12 },
    }
}

fn trials() -> R<&'static Vec<Trials>> {
    static DATA: OnceLock<Vec<Trials>> = OnceLock::new();
    Ok(DATA.get_or_init(|| {
        let mut samples = vec![entry(16, 1, DUPLICATE, 0)];
        for steps in 2..=256 {
            for action in [0, 1] {
                samples.push(entry(steps, action, &rpc(steps, action), samples.len()));
            }
        }
        let tail = entry(16, 1, DUPLICATE, 0);
        vec![
            Trials {
                record: json!({"source":[SOURCE,0,1]}),
                samples,
            },
            Trials {
                record: json!({"source":[SOURCE,0,2]}),
                samples: vec![tail],
            },
        ]
    }))
}

fn approve(steps: u64, action: u64) -> Approval<'static> {
    Approval {
        wtn: SOURCE,
        buyer: 2,
        steps,
        action,
        opening: opening(),
    }
}

fn request(metric: u64, grant: &Approval<'_>, rpc: &[u8]) -> Vec<Value> {
    vec![
        json!(metric),
        json!([grant.wtn, grant.buyer, grant.steps, grant.action, sha(rpc)]),
        json!(hex::encode(grant.opening)),
    ]
}

fn rejected() -> Vec<[usize; 2]> {
    let mut reports = Vec::new();
    let mut reject = |metric: u64, grant: Approval<'_>, input: &[u8], expect: (u32, usize)| {
        let result = execute(metric, &grant, input, |_, _| panic!());
        assert_eq!(result, Err(expect));
        reports.push([expect.0 as usize, expect.1]);
    };
    let input = rpc(16, 1);
    reject(520, approve(16, 1), &[], (4, 1));
    reject(520, approve(16, 1), &vec![7; (1 << 20) + 1], (4, 1));
    reject(520, approve(16, 1), &vec![7; 1 << 20], (36, 0));
    reject(520, approve(16, 1), DUPLICATE, (31, 2));
    reject(500, approve(16, 1), &input, (27, 1));
    reject(
        520,
        Approval {
            wtn: "",
            ..approve(16, 1)
        },
        &input,
        (27, 2),
    );
    reject(
        520,
        Approval {
            buyer: 3,
            ..approve(16, 1)
        },
        &input,
        (36, 0),
    );
    reject(
        520,
        Approval {
            wtn: "0000000000000000000000000000000000000000",
            ..approve(16, 1)
        },
        &input,
        (36, 0),
    );
    for steps in [0, 1, 257, u64::MAX] {
        reject(520, approve(steps, 1), &input, (27, 2));
    }
    reject(520, approve(16, 2), &input, (27, 2));
    reject(520, approve(15, 1), &input, (36, 0));
    reject(520, approve(16, 0), &input, (36, 0));
    reject(520, approve(16, 1), &input[1..], (36, 0));
    let mut changed = opening().to_vec();
    changed[120] ^= 1;
    reject(
        521,
        Approval {
            opening: &changed,
            ..approve(16, 1)
        },
        &input,
        (31, 1),
    );
    reject(
        521,
        Approval {
            opening: &changed[..173],
            ..approve(16, 1)
        },
        &input,
        (4, 0),
    );
    changed[108] ^= 1;
    reject(
        521,
        Approval {
            opening: &changed,
            ..approve(16, 1)
        },
        &input,
        (31, 0),
    );
    reports
}

pub fn synthetic(full: bool) -> Value {
    let mut outcomes = [0; 5];
    let mut cases = Vec::new();
    let mut wrong = RESPONSE.to_vec();
    wrong[0] ^= 128;
    for steps in 2..=256 {
        if !full && !matches!(steps, 2 | 16 | 256) {
            continue;
        }
        for action in [0, 1] {
            let grant = approve(steps, action);
            let input = rpc(steps, action);
            let expected = frame(opening(), steps, action);
            assert_eq!(&expected[110..112], &[(steps - 1) as u8, action as u8]);
            for metric in 520..=523 {
                let choose = metric >= 522 || metric == 520 && action == 1;
                let rows = purchase::lower(&request(metric, &grant, &input)).unwrap();
                assert_eq!(rows[0][0], if choose { 25 } else { 0 });
                if !choose {
                    assert_eq!(rows.len(), 3);
                    assert_eq!(rows[2][0], "retain");
                    let result = execute(metric, &grant, &input, |_, _| panic!()).unwrap();
                    assert!(result.is_none());
                    outcomes[0] += 1;
                    continue;
                }
                assert_eq!(rows.len(), 4);
                assert_eq!(rows[3], json!(["frame", [3, 2, 3], hex::encode(&expected)]));
                for (j, out) in [
                    Ok(RESPONSE),
                    Err((21, 17)),
                    Ok(&RESPONSE[1..]),
                    Ok(wrong.as_slice()),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut count = 0;
                    let actual = execute(metric, &grant, &input, |argv, wire| {
                        count += 1;
                        assert_eq!(argv, [3, 2, 3]);
                        assert_eq!(wire, expected);
                        out.map(<[u8]>::to_vec)
                    });
                    assert_eq!(count, 1);
                    let verdict = match j {
                        0 => Ok(Some(RESPONSE.to_vec())),
                        1 => Err((21, 17)),
                        _ => Err((31, 3)),
                    };
                    assert_eq!(actual, verdict);
                    outcomes[j + 1] += 1;
                    cases.push(json!([
                        steps,
                        action,
                        metric,
                        j,
                        count,
                        tag(actual.as_ref().err())
                    ]));
                }
            }
        }
    }
    let faults = rejected();
    json!({"effects":outcomes,"faults":faults,"traces":sha(&serde_json::to_vec(&cases).unwrap())})
}
