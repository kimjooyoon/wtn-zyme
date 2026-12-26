use super::{
    Channel,
    disk::{Rows, packed, receipts, tape, text},
    file, held,
    host::*,
    judge::sha,
};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn refuse(mut cmd: Command, path: &Path, input: &[u8], tag: i32) {
    let before = history(path);
    let out = pipe(&mut cmd, input);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let r = decode(&out.stderr);
    assert!(r[0] == -1 && r[1] == tag, "{r} {tag}");
    check_bytes(&history(path), &before);
}
fn packed_check(c: &mut Channel) -> Value {
    let stage = Stage::new();
    let root = stage.dir("tape");
    let mut events = vec![[2, 65535, 0, 1_000_000_000]; 6];
    events.extend([
        [3, 0, 0, 39],
        [5, 0, 65535, 30],
        [1, 65535, 65535, 0],
        [6, 2, 65535, 0],
        [6, 0, 65535, 0],
        [7, 65535, 0, 18],
        [4, 65535, 0, 20],
        [0, 0, 0, 0],
        [8, 0, 65535, 9],
        [2, 0, 0, u32::MAX as u64],
        [255, 65535, 65535, 0],
    ]);
    let queries = [[0, 65535, 0, 0], [1, 0, 65535, 0], [0, 0, 0, 0]];
    let model = c.call(&json!([
        38,
        ([events.as_slice(), queries.as_slice()].concat())
    ]));
    let (rows, reads) = model[1].as_array().unwrap().split_at(events.len());
    let accepted: Rows = events
        .iter()
        .zip(rows)
        .filter_map(|(&e, r)| (e[0] > 1 && r[0] == 1).then_some(e))
        .collect();
    let data = text(&accepted);
    let rev = hex::decode(sha(&data)).unwrap();
    let debit = accepted.iter().map(|r| r[3]).sum::<u64>();
    let count = accepted.len() as u64;
    let output = receipts(rows, 2047);
    let payload = tape(&events, 2047);
    check_bytes(&run(&mut zyme(), &packed(&payload)), &packed(&output));
    let desc = c.call(&json!([51, 69]));
    let schema = file("ecosystem/protocol.json");
    assert_eq!(
        desc.as_array().unwrap()[..4],
        [json!(51), json!(69), json!(1), json!([0, 65536, 2047])]
    );
    assert!(
        schema["exchange"]
            .as_array()
            .unwrap()
            .contains(&json!([[51, 69], desc]))
    );
    assert_eq!(
        c.call(&json!([51])).as_array().unwrap()[..3],
        schema["rx"].as_array().unwrap()[..3]
    );
    let append = || bridge(&root, 69, true);
    let view = || bridge(&root, 69, false);
    let message = |mask| [vec![3], empty(), tape(&events, mask)].concat();
    let write = message(2047);
    let mut preview = write.clone();
    preview[0] = 1;
    let header = |rev: Vec<u8>, a, b| {
        [
            rev,
            [a, b, debit, count]
                .into_iter()
                .flat_map(u64::to_le_bytes)
                .collect(),
            output.clone(),
        ]
        .concat()
    };
    check_bytes(
        &run(&mut append(), &preview),
        &header(empty(), ALL[7], ALL[9]),
    );
    assert!(history(&root).is_empty());
    refuse(append(), &root, &write[..write.len() - 1], 25);
    refuse(append(), &root, &[write.clone(), vec![0]].concat(), 25);
    for mask in [0, 2049] {
        refuse(append(), &root, &message(mask), 27);
    }
    refuse(
        append(),
        &root,
        &[vec![3], empty(), tape(&vec![[2, 0, 0, 1]; 65537], 2047)].concat(),
        25,
    );
    refuse(view(), &root, &write, 18);
    refuse(view(), &root, &[vec![0], payload.clone()].concat(), 18);
    for (i, bound) in [(7, debit - 1), (9, count - 1)] {
        let mut scope = ALL;
        scope[i] = bound;
        let mut cmd = host(&root, 69);
        cmd.args(scope.map(|v| v.to_string()));
        refuse(cmd, &root, &write, 18);
    }
    check_bytes(
        &run(&mut append(), &write),
        &header(rev.clone(), ALL[7] - debit, ALL[9] - count),
    );
    refuse(append(), &root, &write, 19);
    for mask in [1, 7, 57, 2047] {
        check_bytes(
            &run(&mut view(), &[vec![0], tape(&queries, mask)].concat()),
            &[rev.clone(), vec![0; 32], receipts(reads, mask)].concat(),
        );
    }
    check_bytes(&history(&root), &data);
    json!([
        events.len(),
        count,
        queries.len(),
        payload.len(),
        output.len(),
        sha(&output)
    ])
}
fn writer(p: &Path, mode: u64, rev: &str, scope: &[u64]) -> Command {
    let mut cmd = host(p, mode);
    cmd.arg(rev).args(scope.iter().map(|n| n.to_string()));
    cmd
}
fn matched() -> Value {
    let stage = Stage::new();
    let source = stage.dir("wtn");
    let lanes = [(70, stage.dir("base")), (72, stage.dir("indexed"))];
    for p in [&source, &lanes[0].1, &lanes[1].1] {
        fs::write(p.join("market.deals"), []).unwrap();
    }
    let asks = text(
        &[65535, 0, 64, 0, 65535, 63, 65535, 1, 17, 64, 0, 0]
            .map(|x| [0, x, 0, 0])
            .to_vec(),
    );
    let check = |body: &[u8]| {
        let snap = snapshot(&source, &asks);
        assert_eq!(lines(&snap).len(), 12);
        for (m, p) in &lanes {
            check_bytes(&run(&mut host(p, m + 1), &asks), &snap);
            check_bytes(&history(p), body);
        }
        12
    };
    let mut body = Vec::new();
    let mut counts = [0, 0, check(&body), 0, 0];
    let series = |op: &str, more: &str| {
        (1..60)
            .map(|i| format!("{op} c{i} a0{more}\n"))
            .collect::<String>()
    };
    for (ok,req) in [
        (true,"grant a64 18\ndeposit a0 100\ndeposit a65535 1000000000\ngrant a65535 1000000000\npay a0 a64 3\n".into()),
        (false,"deposit a0 1\nwithdraw a0 99999\ngrant a0 3\n".into()),
        (true,"offer c0 a64 17\noffer c65535 a0 2\n".into()),
        (false,"cancel c0 a0\n".into()),(false,"cancel c0 a64\noffer c0 a0 2\n".into()),
        (true,"withdraw a0 2\ncancel c65535 a0\ncancel c0 a64\n".into()),
        (true,"deposit a0 1000000000\n".repeat(6)),(true,series("offer"," 2")),(true,series("cancel",""))
    ]{
        let rev=sha(&body);
        let req=req.as_bytes();
        let reply=pipe(&mut wtn(&source,"add"),req);
        assert_eq!(reply.status.success(),ok);
        if ok{
            body.extend(req);
            assert_eq!(decode(&reply.stdout)["added"],req.iter().filter(|&&b|b==b'\n').count());
        }else{assert!(String::from_utf8_lossy(&reply.stdout).contains("refused"));}
        check_bytes(&history(&source),&body);
        for (mode,p) in &lanes{
            if ok{check_bytes(&run(&mut writer(p,*mode,&rev,&ALL),req),&reply.stdout);}
            refuse(writer(p,*mode,&rev,&ALL),p,req,if ok{19}else{7});
            counts[3]+=1;
        }
        counts[usize::from(!ok)]+=1;
        counts[2]+=check(&body);
    }
    let revision = sha(&body);
    for (mode, p) in &lanes {
        let reject = |cmd, input: &[u8], code| {
            refuse(cmd, p, input, code);
        };
        for (input, tag) in [
            (vec![], 4),
            (b"deposit a0 1".to_vec(), 13),
            (b"deposit a01 4\n".to_vec(), 27),
            (b"grant a0 1\n\n".to_vec(), 27),
            (b"pay a0 a1 3 # new\n".to_vec(), 27),
            (b"grant a65536 5\n".to_vec(), 27),
            (b"deposit  a0 5\n".to_vec(), 27),
            (b"deposit a0 1\r\n".to_vec(), 27),
            (b"grant a0 1\n".repeat(65537), 4),
            (b"grant a0 1\n".repeat(65536 * 5), 4),
            (b"grant a0 2\n\xff\n".to_vec(), 13),
        ] {
            reject(writer(p, *mode, &revision, &ALL), &input, tag);
            counts[3] += 1;
        }
        for (input, tag) in [
            (vec![], 4),
            (b"balance a0".to_vec(), 27),
            (b"balance a00\n".to_vec(), 27),
            ([asks.clone(), b"#\n".to_vec()].concat(), 27),
            (b"balance a65536\n".to_vec(), 27),
            (b"balance a0\n".repeat(65537), 4),
            (b"balance a65535\njunk".to_vec(), 27),
        ] {
            reject(host(p, mode + 1), &input, tag);
            counts[3] += 1;
        }
        reject(writer(p, *mode, &revision, &[]), b"deposit a0 4\n", 27);
        reject(
            writer(p, *mode, &revision[..62], &ALL),
            b"deposit a0 4\n",
            27,
        );
        counts[3] += 2;
        for (i, bound) in [(0, 3), (2, 0), (6, 0), (7, 6), (8, 3), (9, 1), (4, 1)] {
            let mut scope = ALL;
            scope[i] = bound;
            let req: &[u8] = if i == 4 {
                b"offer c61 a0 2\n"
            } else {
                b"deposit a1 4\npay a1 a2 3\n"
            };
            reject(writer(p, *mode, &revision, &scope), req, 18);
            counts[3] += 1;
        }
    }
    for req in [b"season\n".as_slice(), b"deposit alias 12\n"] {
        add(&source, req);
        body.extend(req);
        for (mode, p) in &lanes {
            fs::write(p.join("market.deals"), &body).unwrap();
            refuse(
                writer(p, *mode, &sha(&body), &ALL),
                p,
                b"deposit a0 1\n",
                26,
            );
            counts[3] += 1;
        }
        counts[2] += check(&body);
    }
    for (mode, p) in &lanes {
        fs::write(p.join("market.deals"), b"key x\n").unwrap();
        refuse(
            writer(p, *mode, &sha(b"key x\n"), &ALL),
            p,
            b"deposit a0 1\n",
            18,
        );
        counts[3] += 1;
    }
    let p = &lanes[0].1;
    fs::write(p.join("market.deals"), []).unwrap();
    let batch = b"deposit a0 1\ngrant a1 2\n";
    let mut results = std::thread::scope(|s| {
        [70, 72]
            .map(|mode| s.spawn(move || pipe(&mut bridge(p, mode, true), batch)))
            .map(|t| t.join().unwrap())
    });
    results.sort_by_key(|o| o.status.code());
    assert!(results[0].status.success() && results[1].status.code() == Some(1));
    assert_eq!(results[0].stdout, b"{\"added\":2}\n");
    assert_eq!(decode(&results[1].stderr), json!([-1, 19, 0]));
    check_bytes(&history(p), batch);
    counts[4] += 1;
    json!(counts)
}
pub(super) fn check(c: &mut Channel) -> Value {
    json!({"tape":packed_check(c),"matched":matched(),"held":held::check(c),"commit_view":super::joined::check(c),"view_bin":super::joined::check_view(c),"program":super::joined::program::check(c),"scope":super::joined::program::scope(c)})
}
