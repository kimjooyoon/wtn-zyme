use serde_json::{Value, json};
use sha2::{Digest, Sha256};
#[path = "../../../../tests/original/review_rule.rs"]
mod reference;
pub const ROWS: usize = 8192;
pub const PAIRS: usize = 31;
pub const IMAGE_LIMIT: u64 = 2 << 20;
pub const REPORT_LIMIT: usize = 24 << 10;
pub type Row = [u64; 7];

pub fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn original(row: Row) -> u64 {
    use reference::Action::*;
    let [op, book, slot, rev, source, award, seen] = row;
    let Some(action) = usize::try_from(op)
        .ok()
        .and_then(|i| [Read, Reopen, Confirm].get(i).copied())
    else {
        return 0;
    };
    let bound = book != 0 && slot != 0 && book == source && slot == award;
    reference::step(rev, seen, bound, action).unwrap_or(0)
}

pub fn row(kind: usize, i: u64) -> Row {
    let r = i.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(17);
    let slot = 1 + (r >> 48) % 64;
    let rev = r.max(1);
    let mut x = [r % 3, 42, slot, rev, 42, slot, rev];
    match kind {
        0 => {
            x[0] = 0;
            x[3] |= 1;
            x[6] = x[3];
        }
        1 => match r % 13 {
            0 => x[4] = 7,
            1 => x[5] += 1,
            2 => x[6] -= 1,
            3 => x[0] = 4,
            _ => {}
        },
        2 => {
            x[3] = u64::MAX - i % 2;
            x[6] = x[3];
        }
        3 => x[6] = rev - 1,
        _ => unreachable!(),
    }
    x
}

pub fn quantiles(mut samples: [u64; PAIRS]) -> [u64; 3] {
    samples.sort_unstable();
    [
        samples[PAIRS / 2],
        samples[(PAIRS * 95).div_ceil(100) - 1],
        samples[PAIRS - 1],
    ]
}

pub const NAMES: [&str; 4] = ["read", "mixed", "boundary", "stale"];

pub fn speed_target(stats: [[u64; 3]; 3]) -> [bool; 2] {
    [1, 2].map(|arm| stats[arm][1] > 0 && stats[arm][1] as u128 * 1000 <= stats[0][1] as u128)
}

pub fn compare(stats: [[u64; 3]; 3], projected: [u64; 3]) -> Value {
    let wins = stats.map(|ref_ns| ref_ns.iter().zip(projected).all(|(base, n)| n < *base));
    let stable = |t: [u64; 3]| u128::from(t[1]) * 100 <= u128::from(t[0]) * 103;
    let steady = stable(stats[0]) && stable(stats[2]) && stable(projected);
    let speed = u128::from(projected[1]) * 1000 <= u128::from(stats[0][1]);
    json!({"faster_all_quantiles":wins,"within_3pct":steady,"p95_1000x":speed,
        "qualified_time_only":steady && wins.into_iter().all(|v|v),"promote":false})
}

pub fn spec() -> Value {
    let spec = wtn_zyme::review_ir();
    let rule = include_bytes!("../../../../tests/original/review_rule.rs");
    assert_eq!(spec["wtn"][2], digest(rule));
    spec
}

pub fn report(
    origin: Value,
    cases: Value,
    spec: &Value,
    build: &Value,
    image: u64,
    discovery: Value,
    checkpoint: Value,
) -> Value {
    let ir: Vec<u8> = serde_json::from_value(spec["ir"].clone()).unwrap();
    json!({
        "v":6,"feature":"wtn-zyme#reward.review_revision","wtn":spec["wtn"],"build":build,
        "checkpoint":checkpoint,
        "discovery":discovery,
        "image_B":image,"ci_image_limit_B":IMAGE_LIMIT,
        "projector":["wtn-zyme#reward.review_batch",
          digest(include_bytes!("../../../../src/kernel/projector.rs")),
          digest(include_bytes!("../../../../src/kernel/projector/certify.rs"))],
        "origin":origin,"ir_sha256":digest(&ir),
        "model_sha256":digest(include_bytes!("../../../../proof/ledger/award.smt2")),
        "meter_sha256":digest(include_bytes!("../../../../bridge/examples/review-cost.rs")),
        "series_sha256":digest(include_bytes!("series.rs")),
        "profile":"release","pairs":PAIRS,"arms":["wtn","kernel","batch"],
        "order":["wtn","kernel","batch","projector"],"rotation":4,
        "unit":"prepared_projection_ns","stats":["p50","p95","max"],
        "shared_input_output_B":ROWS*8*8,"heap":"allocator_increment_excludes_preallocated_io",
        "cases":cases,"authority":[],"retry":false,"promote":false,
        "scope":"synthetic_transition_only","rss":null
    })
}
