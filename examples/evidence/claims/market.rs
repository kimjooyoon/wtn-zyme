use super::{
    draft::{bytes, checked, probe},
    *,
};
const N: u16 = 1536;
const READ: &[u8] = b"balance a2\n";
const POLICY: [u64; 7] = [2, 2, 0, 1535, 14000, 600, 300];
pub(super) const LIMITS: Grant = [3, 2, 2, 0, 1535, 0, 0, 14000, 600, 300];
type Offer = (u16, u32, u8);

fn reward(i: u16) -> u64 {
    2 + (73 * u64::from(i) + 5) % 199
}

fn cash() -> u64 {
    70000 - (0..N).step_by(7).map(reward).sum::<u64>()
}

pub(super) fn remaining(p: &Plan) -> u64 {
    cash() - p.grant[7]
}

fn fixture() -> (Vec<u8>, Vec<u8>) {
    let mut text = String::from("deposit a1 200000\ndeposit a2 70000\ndeposit a3 200000\n");
    let mut search = String::from("balance a2\n");
    for i in 0..N {
        let (payer, to) = match i % 7 {
            0 => ("a2", ""),
            1 => ("a1", " a3"),
            2 | 3 => ("a1", " a2"),
            _ => ("a1", ""),
        };
        writeln!(text, "offer c{i} {payer} {}{to}", reward(i)).unwrap();
        writeln!(search, "claim c{i}").unwrap();
    }
    (text.into_bytes(), search.into_bytes())
}

struct Oracle {
    eligible: Vec<Offer>,
    selected: Vec<Offer>,
    grant: Grant,
    writes: Vec<u8>,
    stats: [u64; 5],
}

fn decide(snapshot: &[u8]) -> Oracle {
    let replies = lines(snapshot);
    assert_eq!(replies.len(), usize::from(N) + 1);
    assert_eq!(replies[0]["who"], "a2");
    let funds = replies[0]["has"].as_u64().unwrap();
    assert_eq!(funds, cash());
    let mut eligible = Vec::new();
    for (i, c) in (0..N).zip(&replies[1..]) {
        assert_eq!(c["claim"], format!("c{i}"));
        if c["phase"] != "offered" || c["payer"] == "a2" {
            continue;
        }
        let side = match c["by"].as_str().unwrap() {
            "" => 0,
            "a2" => 1,
            _ => continue,
        };
        let bond = u32::try_from(4 * c["reward"].as_u64().unwrap()).unwrap();
        eligible.push((i, bond, side));
    }
    let cap = funds.min(POLICY[4]);
    let mut sorted = eligible.clone();
    sorted.retain(|o| u64::from(o.1) <= POLICY[5]);
    sorted.sort_by_key(|o| (o.1, o.0));
    let mut used = 0;
    let mut assigned = 0;
    let mut total = 0;
    let mut writes = String::new();
    for &(id, price, side) in &sorted {
        if used == POLICY[6] as usize || total + u64::from(price) > cap {
            break;
        }
        writeln!(writes, "claim c{id} a2").unwrap();
        total += u64::from(price);
        assigned += u64::from(side);
        used += 1;
    }
    assert!(assigned > 0 && assigned < used as u64 && used < POLICY[6] as usize);
    let next = u64::from(sorted[used].1);
    assert!(total + next > cap);
    let peak = u64::from(sorted[used - 1].1);
    let stats = [
        sorted.len() as u64,
        assigned,
        cap,
        next,
        writes.len() as u64,
    ];
    let grant = [259, 2, 2, 0, 1535, 0, 0, total, peak, used as u64];
    sorted.truncate(used);
    Oracle {
        eligible,
        selected: sorted,
        grant,
        writes: writes.into_bytes(),
        stats,
    }
}

pub(super) fn pipeline(
    root: &Path,
    p: &Plan,
    search: &[u8],
    side: usize,
    rss: bool,
) -> (Vec<u8>, u64, Option<Vec<u64>>) {
    if side == 0 {
        let (source, x) = observe(&mut wtn(root, "snapshot"), search, rss);
        let oracle = decide(&source);
        check_bytes(&oracle.writes, &p.writes);
        let (a, y) = observe(&mut wtn(root, "add"), &oracle.writes, rss);
        let (b, z) = observe(&mut wtn(root, "snapshot"), READ, rss);
        return (
            [a, b].concat(),
            if rss { x.max(y).max(z) } else { x + y + z },
            Some(vec![x, y, z]),
        );
    }
    let (result, x) = observe(&mut probe(90, root, &p.rev, LIMITS), &p.frame, rss);
    assert_eq!(decode(&result), p.request[2]);
    let (out, y) = observe(&mut p.submit(root), &result, rss);
    (out, if rss { x.max(y) } else { x + y }, Some(vec![x, y]))
}

fn mixed(c: &mut Channel) {
    let stage = Stage::new();
    let root = stage.dir("mixed");
    let src = format!(
        "deposit a1 100\ndeposit a2 22\noffer c0 a1 3 a2\noffer c1 a1 2 a3\noffer c2 a1 2 sha256-{}\noffer c3 a2 2\noffer c4 a1 2\ncancel c4 a1\noffer c5 a1 2\noffer c6 a1 4 a2\n",
        "a".repeat(64)
    );
    add(&root, src.as_bytes());
    let rev = sha(&history(&root));
    let limits = [3, 2, 2, 0, 7, 0, 0, 100, 40, 4];
    let policy = |kind| json!([2, kind, 0, 7, 100, 40, 4]);
    for (kind, ids) in [
        (0, json!([[5, 8, 0]])),
        (1, json!([[0, 12, 1]])),
        (2, json!([[5, 8, 0], [0, 12, 1]])),
    ] {
        let draft = checked(90, &root, &rev, limits, &bytes(&policy(kind)));
        let expected = c.call(&json!([
            64,
            90,
            rev,
            policy(kind),
            20,
            [[0, 12, 1], [5, 8, 0], [6, 16, 1]]
        ]));
        assert_eq!(draft, expected);
        let page = checked(94, &root, &rev, limits, &bytes(&json!([draft, 0, 32])));
        assert_eq!(page, json!([64, 94, draft[2][3], 0, ids, null]));
    }
    reject(&root, probe(84, &root, &rev, limits), b"[2,[0]]", 7);
    reject(
        &root,
        probe(90, &root, &rev, limits),
        b"[2,1,1,5,100,40,4]",
        7,
    );
    reject(
        &root,
        probe(90, &root, &rev, limits),
        b"[2,2,0,7,8,9,4]\n",
        27,
    );
}

fn denied(c: &mut Channel, root: &Path, p: &Plan) {
    let draft = &p.request[2];
    let input = bytes(draft);
    let inspect = || probe(94, root, &p.rev, LIMITS);
    let watch = bytes(&json!([draft, 0, 1]));
    let mut limits = LIMITS;
    limits[4] -= 1;
    reject(root, probe(90, root, &p.rev, limits), &p.frame, 18);
    reject(root, probe(94, root, &p.rev, limits), &watch, 18);
    reject(root, inspect(), &bytes(&json!([draft, 0, 33])), 4);
    reject(root, inspect(), &bytes(&json!([draft, p.grant[9], 1])), 4);
    reject(root, p.command(root, 92, p.grant, &sha(&[])), &input, 31);
    let mut short = p.grant;
    short[7] -= 1;
    reject(root, p.command(root, 92, short, &p.tag), &input, 18);
    reject(root, p.submit(root), &[&input[..], b"\n"].concat(), 27);
    let forged = c.call(&json!([64, 90, p.rev, POLICY, cash(), [[1, 8, 0]]]));
    reject(root, inspect(), &bytes(&json!([forged, 0, 1])), 31);
    reject(
        root,
        p.command(root, 92, p.grant, forged[2][3].as_str().unwrap()),
        &bytes(&forged),
        31,
    );
    add(root, b"deposit a2 1\n");
    reject(root, probe(90, root, &p.rev, LIMITS), &p.frame, 19);
    reject(root, inspect(), &watch, 19);
    reject(root, p.submit(root), &input, 19);
}

pub(super) fn check(c: &mut Channel) -> (Vec<u8>, Plan, Vec<u8>, Value) {
    mixed(c);
    let stage = Stage::new();
    let root = stage.dir("native");
    let (initial, search) = fixture();
    add(&root, &initial);
    check_bytes(&initial, &history(&root));
    let rev = sha(&initial);
    let source = snapshot(&root, &search);
    let Oracle {
        eligible,
        selected,
        grant,
        writes,
        stats,
    } = decide(&source);
    let mut terms = Vec::new();
    for &(id, bond, side) in &selected {
        terms.extend(id.to_le_bytes());
        terms.extend(bond.to_le_bytes());
        terms.push(side);
    }
    let data = json!([POLICY, sha(&terms), grant, stats]);
    let tag = bind(92, &rev, &bytes(&data));
    let draft = json!([64, 90, [92, 3, rev, tag], data]);
    let frame = bytes(&json!(POLICY));
    assert_eq!(checked(90, &root, &rev, LIMITS, &frame), draft);
    assert_eq!(
        c.call(&json!([64, 90, rev, POLICY, cash(), eligible])),
        draft
    );
    let request = json!([64, 91, draft, tag, grant]);
    let cost = [
        grant[9],
        grant[7],
        1,
        writes.len() as u64,
        (writes.len() + READ.len()) as u64,
    ];
    assert_eq!(
        c.call(&request),
        json!([64, draft[2], cost, draft.to_string()])
    );
    let mut at = 0;
    for chunk in selected.chunks(32) {
        let query = bytes(&json!([draft, at, 32]));
        let page = checked(94, &root, &rev, LIMITS, &query);
        let end = at + chunk.len();
        assert_eq!(
            page,
            json!([
                64,
                94,
                tag,
                at,
                chunk,
                (end < selected.len()).then_some(end)
            ])
        );
        at = end;
    }
    assert_eq!(at, selected.len());
    let plan = Plan {
        mode: 92,
        questions: READ,
        request,
        frame,
        grant,
        tag,
        rev,
        writes,
    };
    denied(c, &root, &plan);
    let controls = json!({"v":1,"graph":[713,714,715,716,717,723],"dispatch":false,"retry":false,
        "n":selected.len(),"cash":cash(),"stats":stats,"pages":selected.len().div_ceil(32),
        "scope":"dense_plain_snapshot_add_balance_native_processes_external_approval",
        "projection":digest(&[&search,&source]),"refused":[7,7,27,18,18,4,4,31,18,27,31,31,19,19,19]});
    (initial, plan, search, controls)
}
