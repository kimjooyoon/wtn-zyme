use super::{
    Channel, host, inputs,
    judge::sha,
    quotes::{prepare, unchanged},
    selected::{command, fixture, quote},
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(super) fn probe(exe: &Path, root: &Path, needs: &str, deals: &str) -> Value {
    let answer = host::run(&mut command(exe, root, "65", "0"), &[]);
    let pair = json!([sha(needs.as_bytes()), sha(deals.as_bytes())]);
    assert_eq!(host::decode(&answer), json!([65, 0, pair]));
    pair
}

pub(super) fn trace(
    c: &mut Channel,
    exe: &Path,
    root: &Path,
    req: &Value,
    wtn: &[u8],
) -> (Value, Value) {
    let input = host::line(req);
    let answer = host::run(&mut command(exe, root, "65", "1"), &input);
    assert!(answer.len() <= 310);
    let receipt = host::decode(&answer);
    let packet = json!([wtn.len(), sha(wtn)]);
    assert_eq!(receipt[5], packet);
    let check = c.call(&json!([65, 5, req, receipt, packet]));
    assert_eq!(check[0], 65);
    assert_eq!(check[1], 5);
    assert_eq!(check[2], c.call(req)[2]);
    (receipt, check)
}

fn variant(case: usize) -> (String, String, &'static str) {
    if (6..10).contains(&case) {
        let (mut catalog, ledger, ..) = inputs::fixture(case - 6);
        for n in 0..8 {
            catalog.push_str(&format!("need n{n} by ann wants summary cost<=30\n"));
        }
        return (catalog, ledger.replace("n.part", "n1.part"), "n");
    }
    let (mut catalog, mut ledger) = fixture(if case == 4 { 1 } else { 50 }, "z y", "");
    let prefix = if case == 3 { "n." } else { "n" };
    for i in 0..8 {
        if case == 1 && i == 6 {
            continue;
        }
        let (buyer, terms) = match (case, i) {
            (1, 2) => ("cat", "wants z y cost<=9"),
            (1, 3) => ("ann", "wants z y cost<=8"),
            (1, 4) => ("ann", "wants z y cost<=1"),
            (1, 5) => ("ann", "wants x"),
            (10, 1) => ("ann", "wants z y cost<=10"),
            (10, 3) => ("ann", "wants z y"),
            (10, 5) => ("ann", "wants z y liked=2 cost<=9"),
            (10, 7) => ("ann", "has x wants z y cost<=9"),
            _ => ("ann", "wants z y cost<=9"),
        };
        catalog.push_str(&format!("need {prefix}{i} by {buyer} {terms}\n"));
    }
    match case {
        1 => {
            ledger.push_str("deposit cat 100\n");
            catalog.push_str("retract n7 by ann\n");
        }
        2 => ledger
            .push_str("offer n1.pair ann 4 bob\noffer n3.pair ann 4 bob\ncancel n3.pair ann\n"),
        5 => catalog = catalog.replace("product pair ", "product left.pair "),
        _ => {}
    }
    (catalog, ledger, prefix)
}

pub(super) fn controls(c: &mut Channel, exe: &[PathBuf; 2]) -> Value {
    let stage = host::Stage::new();
    let roots = ["native", "bound"].map(|key| stage.dir(key));
    let root = &roots[1];
    let candidate = &exe[1];
    let reject = |bytes: &[u8]| {
        for mode in ["-", "1"] {
            let out = host::pipe(&mut command(candidate, root, "65", mode), bytes);
            assert_eq!(out.status.code(), Some(2));
            assert!(out.stdout.is_empty() && out.stderr.is_empty());
        }
    };
    let mut rows = Vec::new();
    for case in 0..11 {
        let (catalog, ledger, prefix) = variant(case);
        for r in &roots {
            prepare(r, &catalog, &ledger);
        }
        let pair = probe(candidate, root, &catalog, &ledger);
        let req = json!([65, 4, pair, [prefix, 0, 1, 8, 16]]);
        let frame = host::line(&req);
        let names = (0..16)
            .map(|i| format!("{prefix}{}\n", i % 8))
            .collect::<String>();
        let reference = host::run(&mut quote(&exe[0], &roots[0], "-"), names.as_bytes());
        let direct = host::run(&mut quote(candidate, root, "-"), names.as_bytes());
        let compiled = host::run(&mut command(candidate, root, "65", "-"), &frame);
        host::check_bytes(&reference, &direct);
        host::check_bytes(&reference, &compiled);
        let (receipt, check) = trace(c, candidate, root, &req, &reference);
        let path = &check[4];
        let replies = host::lines(&reference);
        assert_eq!(replies.len(), 16);
        assert_eq!(replies[..8], replies[8..]);
        for i in 0..8 {
            let status = path[i][0].as_u64().unwrap();
            if status == 3 {
                assert_eq!(path[i + 8], json!([3, i + 8]));
            } else {
                assert_eq!(path[i + 8], json!([2, i]));
            }
            if status == 1 {
                let old = path[i][1].as_u64().unwrap() as usize;
                assert_ne!(replies[i]["quote_id"], replies[old]["quote_id"]);
                assert_eq!(replies[i]["payer"], replies[old]["payer"]);
                assert_eq!(replies[i]["cost"], replies[old]["cost"]);
            }
        }
        match case {
            0 => assert_eq!(check[3], json!([1, 7, 8, 0])),
            1 => {
                assert_eq!(path[1], json!([1, 0]));
                assert_eq!(replies[2]["payer"], "cat");
                for i in 2..8 {
                    assert_ne!(path[i][0], 1);
                }
            }
            2 => {
                for i in [1, 3] {
                    assert_ne!(path[i][0], 1);
                }
            }
            3..=5 => assert_eq!(check[3][1], 0),
            10 => {
                for i in [1, 2, 3, 4, 5, 7] {
                    assert_ne!(path[i][0], 1);
                }
                assert_eq!(replies[1]["cost"], replies[0]["cost"]);
            }
            _ => {
                assert_ne!(path[1][0], 1);
                if case >= 8 {
                    assert_eq!(path[1][0], 3);
                }
            }
        }
        for r in &roots {
            unchanged(r, &catalog, &ledger);
        }
        rows.push(json!([case, receipt, check[3]]));
        if case == 0 {
            prepare(
                root,
                &(catalog.clone() + "need new by z wants y\n"),
                &ledger,
            );
            reject(&frame);
            prepare(root, &catalog, &(ledger.clone() + "deposit ann 1\n"));
            reject(&frame);
            prepare(root, &catalog, &ledger);
            for bad in [
                json!([65, 4, [pair[1], pair[0]], req[3]]),
                json!([65, 4, null, req[3]]),
                json!([65, 4, pair, ["n", 0, 1, 8, 257]]),
                json!([65, 4, pair, ["n", 0, 1, 0, 16]]),
                json!([65, 4, pair, ["a\nbuy", 0, 1, 8, 16]]),
                json!([65, 4, pair, ["n", 4294967295u64, 1, 8, 16]]),
                json!([65, 3, pair, req[3]]),
                json!([65, 4, pair, req[3], 1]),
            ] {
                reject(&host::line(&bad));
            }
            reject(&[frame.clone(), frame.clone()].concat());
            reject(&[frame, vec![b' '; 513]].concat());
            unchanged(root, &catalog, &ledger);
        }
    }
    json!({"rows":rows,"reject":24})
}
