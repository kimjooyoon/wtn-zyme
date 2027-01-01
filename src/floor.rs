use crate::{R, Value, json, tranche::Step};

mod generated;

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2270,
        key: "checkpoint.floor_program",
        name: "pq_floor_ir",
        fields: &["format:1"],
        tags: "pq_floor_ir wtn pq-floor compare predecessor compare-and-swap source proof",
        out: "program, pinned original, status map, no verification or dispatch",
        after: None,
    },
    Step {
        id: 2271,
        key: "checkpoint.floor",
        name: "pq_floor",
        fields: &[
            "1..64 [op:0 init|1 read|2 advance,exists,exact,prev_checkpoint,prev_state,parent,h,r,next_h,next_r]",
        ],
        tags: "pq_floor wtn pq-floor read write init advance checkpoint restore conflict stale",
        out: "digit per row 0 invalid 1 missing 2 exists 3 mismatch 4 conflict 5 init 6 match 7 advance, simulation only",
        after: Some(2270),
    },
];

#[rustfmt::skip]
pub(crate) const COMPARE:&[u8]=&[
    130,10,0,35,129,10,1,10,2,37,10,3,37,10,4,37,10,5,37,35,41,
    10,0,128,40,133,10,1,129,40,131,45,43,45,
    10,0,129,40,129,10,1,129,40,130,10,2,129,40,131,45,32,45,32,45,32,
    10,0,130,40,129,10,1,129,40,131,
    10,3,129,40,10,4,129,40,41,10,5,129,40,41,
    10,6,129,35,41,10,8,10,6,43,129,40,41,10,9,10,7,43,129,40,41,
    131,45,32,45,32,45,32,45,48,
];

pub fn ir() -> Value {
    json!({
        "wtn":["84030c55c7ec21dc802ffe758501bb6474ecb345","src/bin/wtn-asset/pq/floor_rule.rs",
         "6e5145f55f89605eae0d6f94b443822283b7aabf26caabfbe040e7cc13654f38"],
        "successor":crate::checkpoint::ir()["wtn"],
        "pq_floor":[COMPARE,STEPS[1].fields,["invalid","pq_floor_missing","pq_floor_exists",
            "pq_floor_mismatch","pq_floor_conflict","init","read","advance"]],
        "proof":"proof/ledger/floor.smt2","scope":"locked_comparison_only","effects":[],"validates":[],
        "requires":["wtn-asset pq-floor","independent_latest","certificate","verified_release_for_write","locked_local_record"],
        "sign":false,"current":null,"authority":[],"retry":false
    })
}

#[inline]
pub fn compare(row: &[u64; 10]) -> R<u64> {
    generated::compare(row).map(|[x]| x).ok_or((7, 0))
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    match (op, args) {
        ("pq_floor_ir", [n]) if n.as_u64() == Some(1) => Ok(ir()),
        ("pq_floor", [rows]) => crate::checkpoint::batch(rows, compare, b"01234567"),
        _ => Err((27, 0)),
    }
}
