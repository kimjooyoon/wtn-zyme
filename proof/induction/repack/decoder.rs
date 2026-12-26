mod batch;
mod store;
#[path = "../ordered/wire.rs"]
mod wire;

use batch::{Batch, View, preview};
use serde_json::{Value, from_slice, json, to_vec};
use std::{env, fmt::Write as _, fs};
use store::{Store, adapt, verify_reads};
use wire::{Wire, sha};

fn digest(value: &Value) -> String {
    sha(&to_vec(value).unwrap())
}

struct Case {
    id: usize,
    amounts: [u64; 3],
    prior: View,
    failure: usize,
    after: View,
}

impl Case {
    fn certify(&self, reply: &Value, code: &mut String, names: &mut Vec<String>) {
        let Self {
            id,
            amounts: [grant, deposit, count],
            prior,
            failure,
            after,
        } = self;
        let n = count - 1;
        let raw: Vec<[usize; 3]> = serde_json::from_value(reply[2].clone()).unwrap();
        let marks = raw
            .iter()
            .map(|[i, p, w]| format!("({i},{p},{w})"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(code, "def packet{id} : Reply := ⟨{},[{}]⟩", reply[1], marks).unwrap();
        writeln!(code, "theorem bytes{id} : emit accounts 0 (batch {grant} {deposit} {n}) = packet{id} := by decide +kernel").unwrap();
        writeln!(code, "theorem state{id} : sample {prior:?} {grant} {deposit} {count} = ({failure},{after:?}) := by decide +kernel").unwrap();
        writeln!(code, "theorem result{id} : observe {prior:?} (nodes (batch {grant} {deposit} {n})) packet{id} = some ({failure},{after:?}) := (observed {prior:?} {grant} {deposit} {n} packet{id} bytes{id}).trans (congrArg some state{id})").unwrap();
        writeln!(code, "theorem raw{id} : payload accounts packet{id}.data = some (events accounts (batch {grant} {deposit} {n})) := recovered (nodes (batch {grant} {deposit} {n})) packet{id} _ ((read_iff _ _ _).mpr bytes{id})").unwrap();
        for kind in ["bytes", "state", "result", "raw"] {
            names.push(format!("``{kind}{id}"));
        }
    }
}

fn main() {
    let source = include_bytes!("ledger.json");
    let spec: Value = from_slice(source).unwrap();
    let snapshot = &spec["observed"];
    let receipts = snapshot["receipts"].as_array().unwrap();
    assert_eq!(receipts.len(), 19);
    let table: Value = from_slice(include_bytes!("../../../streams/target.json")).unwrap();
    let pick = env::args().nth(1).and_then(|x| x.parse::<usize>().ok());
    let mut z = Wire::open();
    let mut stores = env::var_os("REPLAY").map(|_| (Store::open("direct"), Store::open("chosen")));
    let mut submitted = vec![];
    let mut settled = Value::Null;
    let mut issued = 0;
    let mut locations = vec![];
    let mut receipt_hashes = vec![];
    let mut prior = [0u64; 7];
    let mut history = vec![];
    let mut journal = vec![];
    let mut evidence = Value::Null;
    let mut checked = Vec::new();
    let mut code = String::from("import Payload\nopen Repack Repack.Codec\n");
    let mut names = vec![];
    let mut witnesses = vec![];
    let mut baseline = None;
    let mut digests = vec![];
    for id in (0..18).chain([20, 21, 22, 19, 18]) {
        let old = receipts.get(id);
        let amounts: [u64; 3] = match id {
            19 => [0, 192, 8],
            20 => [0, 1_000_000_001, 8],
            21 => [0, u64::MAX, 8],
            22 => [1, 1_000_000_001, 8],
            _ => serde_json::from_value(old.unwrap()[6].clone()).unwrap(),
        };
        let [grant, deposit, count] = amounts;
        assert!(grant <= 1_000_000_000 && deposit > 0 && (id > 19 || deposit <= 1_000_000_000));
        assert!((1..=2044).contains(&count));
        let batch = Batch::new(grant, deposit, count as usize);
        let (direct, packet, reply) = batch.compile(&mut z);
        assert_eq!(direct[1], digest(&json!([1, table, direct[2]])));
        let (failure, after) = preview(&mut z, &history, &batch.rows, prior);
        let case = Case {
            id,
            amounts,
            prior,
            failure,
            after,
        };
        let payload = digest(&reply);
        let plan = digest(&packet);
        let before = sha(&journal);
        if matches!(id, 16 | 17 | 19) {
            let layout = json!([
                direct[1],
                direct[2],
                packet[0],
                batch.map,
                batch.data.len(),
                prior,
                before
            ]);
            assert_eq!(&layout, baseline.get_or_insert_with(|| layout.clone()));
            assert!(!digests.iter().any(|(p, k)| p == &payload || k == &plan));
            digests.push((payload.clone(), plan.clone()));
            witnesses.push([id, deposit as usize, failure, batch.data.len()]);
        }
        case.certify(&reply, &mut code, &mut names);
        if matches!(id, 0 | 1 | 16 | 17 | 19..=22)
            && let Some((flat, chosen)) = &mut stores
        {
            let left = flat.submit(&adapt(&direct));
            let right = chosen.submit(&adapt(&packet));
            assert_eq!(left, right);
            assert_eq!(left[4], reply);
            let mut logged = journal.clone();
            if failure == 0 {
                assert_eq!(left[0], 0);
                assert_eq!(left[1], json!({"added":batch.rows.len()}));
                logged.extend_from_slice(&batch.data);
                issued += grant + deposit;
            } else {
                assert_eq!(left[0], 1);
                assert!(left[1]["because"].is_string());
                assert_eq!(left[1]["error"], "refused");
            }
            let actual = left[1].get("statement").map(|v| v.as_u64().unwrap());
            let expected = (failure > 1).then_some(failure as u64);
            assert_eq!(actual, expected);
            locations.push(json!([id, failure, left[0], actual]));
            receipt_hashes.push(digest(&left[1]));
            let field = actual.map_or_else(|| "none".to_owned(), |j| format!("some {j}"));
            writeln!(code,"theorem receipt{id} : report true (observe {prior:?} (nodes (batch {grant} {deposit} {})) packet{id}) = some ({},{field}) := by rw [result{id}]; rfl",count-1,left[0]).unwrap();
            names.push(format!("``receipt{id}"));
            assert_eq!(left[2], sha(&logged));
            flat.verify(&logged);
            chosen.verify(&logged);
            verify_reads(&left[3], after, issued);
            submitted.push(id);
            if let Some(row) = old {
                assert_eq!(row[4], digest(&left[1]));
            } else if id == 19 {
                assert_eq!(receipts[1][4], digest(&left[1]));
                assert_ne!(receipts[1][3], left[2]);
                settled = json!({"stores":2,"ids":submitted,"bytes":logged.len(),"revision":left[2],
                    "events":history.len()+batch.rows.len(),"issued":issued,"receipt":digest(&left[1]),
                    "locations":locations,"receipt_set":digest(&json!(receipt_hashes))});
            }
        }
        if let Some(row) = old {
            if failure == 0 {
                history.extend_from_slice(&batch.rows);
                journal.extend_from_slice(&batch.data);
            } else {
                assert_eq!(after, prior);
            }
            let fields = row.as_array().unwrap();
            assert_eq!(
                json!(fields[..4]),
                json!([id, packet[0], failure, sha(&journal)])
            );
            assert_eq!(
                json!(fields[5..]),
                json!([after, amounts, direct[1], payload, plan])
            );
            prior = after;
        } else if id == 19 {
            assert_eq!((failure, after), (0, [0, 0, 19, 437, 4, 44, 72]));
        } else {
            assert_eq!((failure, after), (if id == 22 { 2 } else { 1 }, prior));
        }
        checked.push(json!([id, before, amounts, payload, plan, failure, after]));
        if pick == Some(id) {
            evidence = json!([
                id, before, amounts, direct[1], payload, plan, failure, after
            ]);
        }
    }
    assert_eq!(witnesses.len(), 3);
    assert_eq!(snapshot["digest"], sha(&journal));
    assert_eq!(snapshot["events"], history.len());
    assert_eq!(snapshot["last"], json!(prior));
    assert_ne!(receipts[16][4], receipts[17][4]);
    assert_eq!(receipts[16][3], receipts[17][3]);
    assert_eq!(receipts[16][5], receipts[17][5]);
    assert_eq!(evidence.is_null(), pick.is_none());
    writeln!(code, "run_cmd Rewards.audit [{}]", names.join(",")).unwrap();
    if let Some(path) = env::var_os("DECODE_TRACE") {
        fs::write(path, code).unwrap();
    }
    let calls = z.calls;
    drop((z, stores));
    println!(
        "{}",
        json!({"reused":receipts.len(),"new":4,"calls":calls,"settled":settled,
       "comparison":witnesses,"snapshot":sha(source),"checked":digest(&json!(checked)),
       "evidence":evidence})
    );
}
