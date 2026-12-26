#[path = "../rewardrestart/fixture.rs"]
mod fixture;
mod host;

use fixture::{Words, decode, digest, docs, expected};
use host::{Host, Peer};
use serde_json::{Value, from_value, json};
use std::{env, fmt::Write, fs};

type Signals = [u8; 4];
type Case = [u8; 6];

fn valid(reply: &Value, slot: usize, k: usize) -> Value {
    assert!(reply.get("error").is_none());
    let result = &reply["result"];
    let words = decode(result);
    assert_eq!(words, expected(k));
    if words[0] < 2 {
        assert_eq!(result["content"].as_array().unwrap().len(), 1);
        let mut clean = result.clone();
        clean.as_object_mut().unwrap().remove("_meta");
        if let Some(t) = clean.as_object_mut().unwrap().remove("resultType") {
            assert_eq!(t, "complete");
        }
        assert_eq!(
            clean,
            json!({"isError":true,"content":[{"type":"text","text":result["content"][0]["text"]}]})
        );
    } else {
        assert_eq!(result["structuredContent"]["id"], "ocr1");
        assert_eq!(result["structuredContent"]["retracted"], matches!(k, 3 | 7));
        assert_eq!(result["content"], json!([]));
    }
    if words[0] != 6 {
        let s = reply.to_string();
        for field in ["gross", "fee", "net", "sponsor", "balance", "pool", "lee"] {
            assert!(!s.contains(&format!("\"{field}\"")), "{s}");
        }
    }
    record(slot, reply, Some(words))
}

fn stage(peer: &mut Peer, k: usize, start: usize, turn: usize, code: u8) -> Vec<Value> {
    (0..3)
        .map(|j| {
            let slot = (turn + j) % 3;
            let id = start + j;
            let reply = peer.call(id, slot);
            if code == 0 {
                valid(&reply, slot, k)
            } else {
                host::error(&reply, id, code);
                record(slot, &reply, None)
            }
        })
        .collect()
}

fn record(slot: usize, reply: &Value, output: Option<Words>) -> Value {
    let (reason, retry) = if let Some(e) = reply.get("error") {
        (
            host::reason(&e["data"]),
            e["data"]["retry_payment"].as_bool().unwrap(),
        )
    } else {
        (0, false)
    };
    json!([slot, reply["id"], reason, retry, output])
}

fn trial(index: usize, [seed, lock, a, b, c, d]: Case) -> Value {
    let k = seed as usize;
    let bad = [a, b, c, d];
    let first = bad.iter().position(|&e| e != 0).unwrap();
    let code = bad[first];
    let mut next = [0; 4];
    next[(first + 1) % 4] = 3 - code;
    let turn = index % 3;
    let modern = index % 2 == 1;
    let h = Host::new(index, docs(k));
    let mut peer = h.open(modern, None);
    let before = stage(&mut peer, k, 100, turn, 0);
    h.install(bad);
    h.restore(bad);
    let unseen = peer.call(103, turn);
    let silent = valid(&unseen, turn, k);
    assert_eq!(h.scan(), [0; 4]);
    let fault = if lock == 0 {
        h.install(bad);
        peer.call(104, turn)
    } else {
        peer.blocked(104, turn, &h, usize::from(lock) - 1, bad)
    };
    let during: Signals = h.scan();
    assert_eq!(during, bad);
    let back = host::error(&fault, 104, code);
    let startup = h.refused(code);
    h.restore(bad);
    h.install(next);
    let slot = (turn + 1) % 3;
    let opposite = peer.call(105, slot);
    host::error(&opposite, 105, code);
    let changed = h.scan();
    h.restore(next);
    let restored = stage(&mut peer, k, 106, (turn + 2) % 3, code);
    drop(peer);
    assert_eq!(h.scan(), [0; 4]);
    let mut single = h.open(!modern, Some(&back));
    let followed = valid(&single.call(109, 0), 0, k);
    drop(single);
    assert_eq!(h.scan(), [0; 4]);
    let mut fresh = h.open(!modern, None);
    let reopened = stage(&mut fresh, k, 110, turn, 0);
    drop(fresh);
    assert_eq!(h.scan(), [0; 4]);
    let old = before
        .into_iter()
        .chain([
            silent,
            record(turn, &fault, None),
            record(slot, &opposite, None),
        ])
        .chain(restored)
        .collect::<Vec<_>>();
    json!([
        seed, lock, turn, during, changed, startup, old, followed, reopened
    ])
}

fn signal(v: &Value) -> &'static str {
    ["none", "some .missing", "some .mismatch"][v.as_u64().unwrap() as usize]
}

fn list(v: &Value, render: impl Fn(&Value) -> String) -> String {
    let xs = v.as_array().unwrap().iter().map(render).collect::<Vec<_>>();
    format!("[{}]", xs.join(","))
}

fn captured(r: &Value) -> String {
    let row = if r[4].is_null() {
        "none".to_string()
    } else {
        format!("RewardRead.typed {}", r[4])
    };
    format!("({0},⟨{1},{2},{3},{row}⟩)", r[0], r[1], signal(&r[2]), r[3])
}

fn proof(rows: &[Value], seeds: &[[u64; 3]]) -> String {
    let mut text = String::from(
        "import Counterexamples\nimport LiveRead\nnamespace RewardSession\nset_option maxRecDepth 8192\nset_option maxHeartbeats 12000000\ndef capture : List Sample := [\n",
    );
    for (i, r) in rows.iter().enumerate() {
        let [mask, status, gross] = seeds[r[0].as_u64().unwrap() as usize];
        assert_eq!(r[7][4][0], status);
        let flags = (0..9)
            .map(|i| (mask >> i & 1 == 1).to_string())
            .collect::<Vec<_>>()
            .join(",");
        let end = if i + 1 == rows.len() { "" } else { "," };
        writeln!(
            text,
            "  ⟨⟨{flags}⟩,{gross},{},{},{},{},{},{},{},{}⟩{end}",
            r[2],
            r[1] != 0,
            list(&r[3], |v| signal(v).into()),
            list(&r[4], |v| signal(v).into()),
            signal(&r[5]),
            list(&r[6], captured),
            captured(&r[7]),
            list(&r[8], captured)
        )
        .unwrap();
    }
    text.push_str(
        "]\ntheorem accepted : capture.all checked = true := by decide +kernel
theorem witnessed : ∀ s ∈ capture, Verified RewardRead.packet s :=
  exact_rows RewardRead.received accepted
theorem changed : capture.all distinct = true := by decide +kernel
theorem rejected : ∀ s ∈ capture, ∀ e ∈ mutations s, checked (replace s e) = false :=
  all_bad accepted changed
run_cmd Rewards.audit [\x60\x60accepted,\x60\x60witnessed,\x60\x60changed,\x60\x60rejected]
end RewardSession\n",
    );
    text
}

fn main() {
    let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let origin: Value = serde_json::from_str(include_str!("../rewardrestart/scope.json")).unwrap();
    let seeds: Vec<[u64; 3]> = from_value(origin["seed"].clone()).unwrap();
    let cases: Vec<Case> = from_value(spec["cases"].clone()).unwrap();
    let selected = env::args()
        .nth(1)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().unwrap());
    let mut rows = Vec::new();
    let mut faults = [0; 2];
    let mut statuses = [0; 7];
    let mut locks = [0; 3];
    let mut simultaneous = 0usize;
    for (i, c) in cases.into_iter().enumerate() {
        let row = trial(i, c);
        faults[row[5].as_u64().unwrap() as usize - 1] += 1;
        statuses[seeds[c[0] as usize][1] as usize] += 1;
        locks[c[1] as usize] += 1;
        simultaneous += usize::from(c[2..].iter().filter(|&&x| x != 0).count() > 1);
        rows.push(row);
    }
    let commitment = hex::encode(digest(&serde_json::to_vec(&rows).unwrap()));
    let mut output = json!({"rust":{"cases":rows.len(),"sha256":commitment,"startup":faults,"locks":locks,"multiple":simultaneous,"status":statuses,
       "reads":13*rows.len(),"blocked":5*rows.len(),"after_reopen":4*rows.len(),"unobserved":rows.len()}});
    if let Some(i) = selected {
        output["selected"] = json!([i, rows[i]])
    }
    if let Some(path) = env::var_os("TRACE_SESSION") {
        fs::write(path, proof(&rows, &seeds)).unwrap()
    }
    println!("{output}");
}
