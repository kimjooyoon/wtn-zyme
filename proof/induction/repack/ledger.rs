mod batch;
mod store;
#[path = "../ordered/wire.rs"]
mod wire;

use batch::{Batch, preview};
use serde_json::{Value, json, to_vec};
use std::{env, fmt::Write as _, fs};
use store::{Store, adapt, verify_reads};
use wire::{Wire, sha};

fn witness(
    live: &mut String,
    names: &mut Vec<String>,
    id: usize,
    batch: &Batch,
    n: usize,
    reply: &Value,
) {
    let front = batch.map.len() - 2 * n;
    let [node, end, _] = batch.map[front];
    let marks = |rows: &[[usize; 3]]| {
        rows.iter()
            .map(|[i, p, w]| format!("({i},{p},{w})"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let args = format!(
        "(⟨{:?},[{}]⟩ : Reply) {node} [{:?},{:?}] {}",
        &batch.data[..end],
        marks(&batch.map[..front]),
        b"pay alpha beta 21\n",
        b"withdraw alpha 3\n",
        n - 1
    );
    let actual: Vec<[usize; 3]> = serde_json::from_value(reply[2].clone()).unwrap();
    writeln!(
        live,
        "def observed{id} : Reply := ⟨{},[{}]⟩",
        reply[1],
        marks(&actual)
    )
    .unwrap();
    writeln!(
        live,
        "theorem trace{id} : repeatTail {args} = observed{id} := by decide +kernel"
    )
    .unwrap();
    writeln!(live, "theorem flat{id} : expanded {args} = observed{id} := (exactReply {args}).symm.trans trace{id}").unwrap();
    names.push(format!("``trace{id}"));
    names.push(format!("``flat{id}"));
}

fn main() {
    let mut z = Wire::open();
    let mut flat = Store::open("direct");
    let mut compact = Store::open("chosen");
    let mut history = Vec::new();
    let mut data = Vec::new();
    let mut prior = [0u64; 7];
    let mut issued = 0;
    let mut names = vec![];
    let mut live = String::from("import Settlement\nopen Repack\n");
    let mut fixtures = vec![(23, 217, 8, 0), (0, 144, 8, 0)];
    for i in 0..8 {
        fixtures.push((0, 24 * i + 20, 8, 2 * i + 2));
        fixtures.push((0, 24 * i + 22, 8, 2 * i + 3));
    }
    fixtures.push((0, 72, 3, 0));
    let mut accepted = 0;
    let mut refused = vec![];
    let mut rejected = 0;
    let mut seen = None;
    let mut receipts = Vec::new();
    for (id, (grant, deposit, n, statement)) in fixtures.into_iter().enumerate() {
        let batch = Batch::new(grant, deposit, n);
        let (direct, packet, reply) = batch.compile(&mut z);
        assert_eq!(packet[0], if n == 8 { 58 } else { 46 });
        let (index, after) = preview(&mut z, &history, &batch.rows, prior);
        assert_eq!(index, statement as usize);
        let request = adapt(&packet);
        if id == 1 {
            seen = Some((packet[1].clone(), packet[3][1].clone()));
        }
        if index > 0 {
            let (old, source_key) = seen.as_ref().unwrap();
            assert_ne!(&packet[1], old);
            assert_eq!(&packet[3][1], source_key);
            for k in [0, 2] {
                let mut bad = request.clone();
                bad[k] = if k == 0 {
                    old.clone()
                } else {
                    json!("0".repeat(64))
                };
                assert_eq!(compact.submit(&bad), json!([-1, 31, 0]));
                compact.verify(&data);
                rejected += 1;
            }
        }
        let a = flat.submit(&adapt(&direct));
        let b = compact.submit(&request);
        assert_eq!(a, b);
        assert_eq!(a[4], reply);
        if index == 0 {
            assert_eq!(a[0], 0);
            assert_eq!(a[1], json!({"added":batch.rows.len()}));
            history.extend_from_slice(&batch.rows);
            data.extend_from_slice(&batch.data);
            issued += grant + deposit;
            accepted += 1;
        } else {
            assert_eq!(a[0], 1);
            assert_eq!(a[1]["statement"], index);
            assert_eq!(a[1]["error"], "refused");
            assert_eq!(prior, after);
            refused.push(index);
        }
        assert_eq!(a[2], sha(&data));
        flat.verify(&data);
        compact.verify(&data);
        verify_reads(&a[3], after, issued);
        writeln!(live,"theorem row{id} : sample {prior:?} {grant} {deposit} {n} = ({index},{after:?}) := by decide +kernel").unwrap();
        names.push(format!("``row{id}"));
        witness(&mut live, &mut names, id, &batch, n, &a[4]);
        receipts.push(json!([
            id,
            packet[0],
            index,
            a[2],
            sha(&to_vec(&a[1]).unwrap()),
            after,
            [grant, deposit, n],
            direct[1],
            sha(&to_vec(&reply).unwrap()),
            sha(&to_vec(&packet).unwrap())
        ]));
        prior = after;
    }
    live.push_str(&format!("run_cmd Rewards.audit [{}]\n", names.join(",")));
    fs::write(env::var_os("LEDGER_TRACE").unwrap(), live).unwrap();
    let calls = z.calls;
    drop((flat, compact, z));
    println!(
        "{}",
        json!({"cases":receipts.len(),"accepted":accepted,"refused":refused,"rejected":rejected,
        "events":history.len(),"bytes":data.len(),"digest":sha(&data),"issued":issued,
        "last":prior,"calls":calls,"receipts":receipts})
    );
}
