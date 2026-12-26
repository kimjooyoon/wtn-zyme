#[path = "../matched/fixture.rs"]
pub mod fixture;

use serde_json::{Value, from_value, json};
use sha2::{Digest, Sha256};
use std::{env, fs};
use wtn_zyme::{Agent, compile};

const SPEC: &[u8] = include_bytes!("../../../ecosystem/equivalence/order/received.json");

fn classify(x: [u64; 10]) -> [u64; 4] {
    let [
        published,
        own,
        retracted,
        exists,
        given,
        payer,
        recipient,
        distinct,
        same,
        n,
    ] = x;
    let fee = n.div_ceil(20);
    let status = if published == 0 {
        0
    } else if own == 0 {
        1
    } else if exists == 0 {
        2 + retracted
    } else if [given, payer, recipient, distinct] != [1; 4] || n <= fee {
        4
    } else if same == 0 {
        5
    } else {
        return [6, n, fee, n - fee];
    };
    [status, 0, 0, 0]
}

fn verify(selected: Option<(u64, u64)>) -> (Value, String, Option<Value>) {
    let spec: Value = serde_json::from_slice(SPEC).unwrap();
    let job = &spec["dag"];
    let mut agent = Agent::certified().unwrap();
    let result = agent.request(&json!([19, job])).unwrap();
    let src: Vec<u8> = from_value(result[1].clone()).unwrap();
    assert_eq!(result, json!([19, src, 10, [], 0, []]));
    assert_eq!(hex::encode(Sha256::digest(&src)), spec["code"]);
    let plan = compile(&src).unwrap();
    assert_eq!(
        agent.request(&json!([4, src])).unwrap(),
        json!([4, plan.graph()])
    );
    assert_eq!(
        agent.request(&json!([12, src])).unwrap(),
        json!([12, plan.artifact()])
    );
    let packet = fixture::packet(&plan, &src, job);
    let mut kernel = plan.kernel().unwrap();
    assert_eq!((plan.arity(), plan.effects(), kernel.width()), (10, 0, 4));
    let mut rows = Vec::<[u64; 10]>::new();
    let mut observed = Vec::new();
    let mut histogram = [0usize; 7];
    for mask in 0..512u64 {
        let mut x = std::array::from_fn(|idx| mask >> idx & 1);
        for n in (0..=40)
            .chain(u64::MAX - 39..=u64::MAX)
            .chain([999_999_999, 1_000_000_000])
        {
            x[9] = n;
            let expected = classify(x);
            let result = kernel.apply(&x).unwrap();
            assert_eq!(result, expected);
            if [0, 1, 2, 19, 20, 21, 1_000_000_000, u64::MAX].contains(&n) {
                assert_eq!(
                    plan.eval_with(&x, &[]).unwrap(),
                    expected.map(|v| json!([0, v]))
                );
            }
            histogram[expected[0] as usize] += 1;
            rows.push(x);
            observed.push(expected);
        }
    }
    for width in [1, 63, 64, 65, 127, 128] {
        let mut batch = vec![[0; 4]; rows.len()];
        for (xs, ys) in rows.chunks(width).zip(batch.chunks_mut(width)) {
            kernel
                .batch(xs.as_flattened(), ys.as_flattened_mut())
                .unwrap();
        }
        assert_eq!(batch, observed);
    }
    let selection = selected.map(|(mask, n)| {
        let mut x = std::array::from_fn(|idx| mask >> idx & 1);
        x[9] = n;
        let row = kernel.apply(&x).unwrap();
        assert_eq!(row, classify(x));
        json!([x, row])
    });
    let source = format!(
        "import Circuit\nimport Quote\nnamespace RewardRead\nopen Zyme\nset_option maxRecDepth 8192\nset_option maxHeartbeats 6000000\ndef packet : Packet := {packet}\n"
    );
    let mut proof = source;
    proof.push_str(
        "def dag := (parseJob packet.job).getD []
theorem checked_packet : check packet = some () := by decide +kernel
theorem parsed : parseJob packet.job = some dag := by decide +kernel
theorem unfolded (f : Facts) (n : UInt64) : source packet f n = circuit f n := by
  rw [source,parsed,Option.bind_some,← dag_observe,Snapshot.strip]
  rfl
theorem received : Faithful packet := compiled checked_packet unfolded
run_cmd Rewards.audit [\x60\x60checked_packet,\x60\x60parsed,\x60\x60unfolded,\x60\x60received]
end RewardRead\n",
    );
    (
        json!({"scalar":rows.len(),"batch":6*rows.len(),"histogram":histogram}),
        proof,
        selection,
    )
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let selected = match &args[..] {
        [] => None,
        [m, v] => match (m.parse::<u64>(), v.parse::<u64>()) {
            (Ok(mask @ 0..=511), Ok(n)) => Some((mask, n)),
            _ => std::process::exit(2),
        },
        _ => std::process::exit(2),
    };
    let (rust, proof, selected) = verify(selected);
    let mut report = json!({"rust":rust});
    if let Some(row) = selected {
        report["selected"] = row;
    }
    if let Some(path) = env::var_os("READ_CASES") {
        fs::write(path, proof).unwrap();
    }
    println!("{report}");
}
