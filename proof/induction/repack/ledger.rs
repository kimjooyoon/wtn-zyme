mod batch;
mod store;
#[path = "../ordered/wire.rs"]
mod wire;
mod witness;

use batch::{Batch, preview};
use serde_json::{json, to_vec};
use std::{env, fmt::Write as _, fs};
use store::{Store, adapt, verify_reads};
use wire::{Wire, sha};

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
            rejected += compact.reject_keys(&packet, seen.as_ref().unwrap(), &data);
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
        witness::witness(&mut live, &mut names, id, &batch, n, &a[4], true);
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
