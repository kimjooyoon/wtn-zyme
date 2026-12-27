use super::*;

pub(super) fn probe(mode: u8, root: &Path, rev: &str, limits: Grant) -> Command {
    let mut cmd = local(root, BIN);
    cmd.arg(mode.to_string())
        .arg(root)
        .arg(rev)
        .args(limits.map(|x| x.to_string()));
    cmd
}

pub(super) fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

pub(super) fn checked(mode: u8, root: &Path, rev: &str, limits: Grant, request: &[u8]) -> Value {
    let before = history(root);
    let out = pipe(&mut probe(mode, root, rev, limits), request);
    assert!(out.status.success(), "{:?}", out.stderr);
    check_bytes(&history(root), &before);
    let draft = decode(&out.stdout);
    check_bytes(&bytes(&draft), &out.stdout);
    draft
}

fn reject_cases() -> Value {
    let stage = Stage::new();
    let dir = stage.dir("denied");
    let root = &dir;
    let input = b"[2,0,1,2]";
    let data = seed(2);
    let rev = sha(&data);
    let limits = [3, 2, 2, 0, 1, 0, 0, 80, 40, 2];
    let cmd = || probe(82, root, &rev, limits);
    reject(root, cmd(), input, 11);
    install(root, &data);
    reject(root, probe(82, root, &sha(&[]), limits), input, 19);
    let fields = [
        (0, 1),
        (0, 2),
        (0, 257),
        (0, 259),
        (1, 3),
        (2, 1),
        (3, 1),
        (4, 0),
        (7, 79),
        (8, 39),
        (9, 1),
    ];
    for (i, v) in fields {
        let mut narrow = limits;
        narrow[i] = v;
        reject(root, probe(82, root, &rev, narrow), input, 18);
    }
    for (v, fault) in [
        ("[2,0,0,2]", 4),
        ("[2,0,1,0]", 4),
        ("[2,1,1,65536]", 4),
        ("[2,0,1,65537]", 4),
        ("[2,[]]", 4),
        ("[2,[1,1]]", 27),
        ("[2,[1,2]]", 18),
        ("[2,[0,1]]\n", 27),
        ("[2,[1,65536]]", 13),
        ("[2,0,1,2,3]", 13),
    ] {
        reject(root, cmd(), v.as_bytes(), fault);
    }
    reject(root, cmd(), &vec![b' '; 65537], 4);
    let mut excluded = Vec::new();
    for (i, tail) in [
        "offer c1 a1 10\n",
        "offer c1 a2 10\n",
        "offer c1 a1 10 a2\n",
        &format!("offer c1 a1 10 sha256-{}\n", "a".repeat(64)),
        "offer c1 a1 10\ncancel c1 a1\n",
        "offer c1 a1 10\nclaim c1 a2\n",
        "",
    ]
    .into_iter()
    .enumerate()
    {
        let available = if i == 0 { 79 } else { 100 };
        let source = format!("deposit a1 100\ndeposit a2 {available}\noffer c0 a1 10\n{tail}");
        let dir = stage.dir(&i.to_string());
        add(&dir, source.as_bytes());
        let rev = sha(&history(&dir));
        reject(&dir, probe(82, &dir, &rev, limits), input, 7);
        let out = pipe(&mut probe(82, &dir, &rev, limits), b"[2,[1,2]]");
        assert!(!out.status.success() && out.stdout.is_empty());
        assert_eq!(decode(&out.stderr), json!([-1, 18, 1]));
        check_bytes(&history(&dir), source.as_bytes());
        excluded.push(rev);
    }
    json!({"scope":fields.len(),"excluded":excluded,"stale":19,"priority":18})
}

fn run(c: &mut Channel, n: usize, irregular: bool) -> Value {
    let stage = Stage::new();
    let root = stage.dir("native");
    let reference = stage.dir("original");
    let (initial, ids, input, amounts) = if irregular {
        let data = b"deposit a1 25\ndeposit a2 100\noffer c0 a1 5\noffer c1 a1 17\noffer c2 a1 3\n";
        (
            data.to_vec(),
            vec![2, 0, 1],
            json!([2, [2, 0, 1]]),
            vec![12, 20, 68],
        )
    } else {
        (
            seed(n),
            (0..n).collect(),
            json!([2, 0, 1, n]),
            vec![40usize; n],
        )
    };
    install(&root, &initial);
    install(&reference, &initial);
    let rev = sha(&initial);
    let limits = [
        3,
        2,
        2,
        0,
        n as u64 - 1,
        0,
        0,
        amounts.iter().sum::<usize>() as u64,
        *amounts.iter().max().unwrap() as u64,
        n as u64,
    ];
    let mut grant = limits;
    grant[0] = 257;
    let input = bytes(&input);
    let draft = checked(82, &root, &rev, limits, &input);
    let terms = ids.iter().zip(amounts).collect::<Vec<_>>();
    assert_eq!(draft, c.call(&json!([64, 82, rev, 2, terms])));
    assert_eq!(draft[5], json!(grant));
    assert_eq!(draft[4], json!([2, 1, [[2]]]));
    if !irregular && n >= 3 {
        assert_eq!(draft[3], json!([3, n, [], [[8, 2, [0, 1], 40]]]));
    }
    let mut rows = String::new();
    for i in ids {
        writeln!(rows, "claim c{i} a2").unwrap();
    }
    let asks = b"balance a2\n";
    let frame = bytes(&json!([draft[3], draft[4]]));
    let size = (frame.len() as u32).to_le_bytes();
    let tag = bind(
        80,
        &rev,
        &[size.as_slice(), &frame, rows.as_bytes(), asks].concat(),
    );
    assert_eq!(draft[2], json!([80, 3, rev, tag]));
    let action = c.call(&json!([63, ["run", "claim_prepare", [draft, tag, grant]]]));
    let built = &action[1]["data"][0];
    assert_eq!(built[1], draft[2], "{action}");
    assert_eq!(built[3].as_str().unwrap().as_bytes(), frame);
    check_bytes(&history(&root), &initial);
    let expected = [add(&reference, rows.as_bytes()), snapshot(&reference, asks)].concat();
    let submit = || {
        let mut cmd = local(&root, BIN);
        cmd.arg("80")
            .arg(&root)
            .arg(&rev)
            .arg(&tag)
            .args(grant.map(|v| v.to_string()));
        cmd
    };
    let out = pipe(&mut submit(), &frame);
    assert!(out.status.success(), "{:?}", out.stderr);
    check_bytes(&expected, &out.stdout);
    let after = history(&reference);
    check_bytes(&after, &history(&root));
    reject(&root, probe(82, &root, &rev, limits), &input, 19);
    reject(&root, submit(), &frame, 19);
    json!([
        n,
        irregular,
        [
            input.len(),
            bytes(&draft).len(),
            frame.len(),
            rows.len() + asks.len()
        ],
        digest(&[&initial, &input, &bytes(&draft), &after, &expected])
    ])
}
pub(super) fn check(c: &mut Channel) -> Value {
    json!({"v":1,"graph":[693,694,695],"refused":reject_cases(),"rows":[run(c,1,false),run(c,3,true),run(c,4096,false)],"dispatch":false,"retry":false})
}
