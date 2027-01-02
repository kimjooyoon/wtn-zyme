use super::Channel;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs::File, io::Write, path::Path, process::Command};

type Event = [u64; 4];
const CAP: u64 = 1_000_000_000;
const MAX: u64 = u64::MAX;
const INSTANCES: &str = "proof/ledger/Instances.lean";

fn examples(mut send: impl FnMut(Vec<Event>)) {
    send(vec![[0, 0, 0, 0]]);
    send(vec![
        [1, 65535, 65535, 0],
        [3, 65535, 0, 3],
        [2, 65535, 0, 99],
        [5, 65535, 65535, 102],
        [1, 1, 65535, 0],
        [6, 0, 65535, 0],
        [5, 1, 65535, 2],
        [6, 65535, 65535, 0],
        [6, 65535, 65535, 0],
        [5, 65535, 65535, 3],
        [1, 2, 65535, 0],
        [7, 65535, 0, 102],
        [4, 0, 0, 96],
        [4, 0, 0, 1],
        [0, 65535, 0, 0],
    ]);
    send(vec![
        [3, 0, 0, 100],
        [2, 0, 0, 7],
        [4, 0, 0, 8],
        [4, 0, 0, 7],
        [7, 0, 0, 20],
        [7, 0, 1, 99],
        [4, 1, 0, 1],
        [0, 1, 0, 0],
        [5, 1, 63, 95],
        [5, 1, 63, 94],
        [6, 1, 63, 0],
        [1, 0, 63, 0],
    ]);
    send(vec![
        [2, 64, 0, CAP],
        [3, 63, 0, CAP],
        [7, 63, 64, CAP],
        [5, 64, 64, CAP],
        [7, 64, 63, CAP],
        [6, 64, 64, 0],
        [4, 64, 0, CAP],
        [0, 63, 0, 0],
    ]);
    send(vec![
        [2, 1, 0, 123],
        [0, 1, 0, 0],
        [1, 1, 0, 0],
        [8, 1, 0, 0],
        [MAX, 1, 0, 0],
        [5, 1, MAX, 5],
        [6, 1, MAX, 0],
        [7, 1, 65536, 3],
        [2, MAX, 0, CAP],
        [3, 1, 0, MAX],
        [4, 1, 1, 1],
        [0, 1, 0, 0],
    ]);
    let mut rows = [63, 0, 7, 31, 62, 1, 32, 40, 64, 65535]
        .map(|k| [2, k, 0, k % 64 + 1])
        .to_vec();
    rows.extend([[3, 63, 0, 32], [3, 64, 0, 1], [2, 1, 0, 5]]);
    rows.extend([[2, 0, 0, CAP]; 5]);
    rows.extend([[7, 0, 64, 3], [4, 62, 0, 1], [4, 1, 0, CAP]]);
    rows.extend([0, 1, 62, 63, 64, 65535, 2].map(|k| [0, k, 0, 0]));
    send(rows);
    for (i, n) in [2, 19, 20, 21, 39, 40, 41, CAP - 1, CAP]
        .into_iter()
        .enumerate()
    {
        let (w, a) = (64 * i as u64, 65535 - i as u64);
        let f = n.div_ceil(20);
        for free in BTreeSet::from([0, f - 1, f, f + 1, n]) {
            send(vec![
                [2, w, 0, n],
                [3, w, 0, free],
                [5, w, a, n],
                [1, a, a, 0],
                [6, a, a, 0],
                [6, w, a, 0],
                [7, w, a, n],
                [0, a, 0, 0],
                [4, a, 0, n - f],
                [0, w, 0, 0],
            ]);
        }
    }
}

fn extended(mut send: impl FnMut(Vec<Event>)) {
    for (start, step, len, period) in [(65535, 1, 1051, 1), (5, 96, 2048, 11), (99, 5687, 3172, 83)]
    {
        let keys: Vec<u64> = (0..len).map(|i| (start + step * i) % 65536).collect();
        let mut rows = vec![];
        for (i, &k) in keys.iter().enumerate() {
            let n = if i == keys.len() / 2 {
                1023
            } else {
                i as u64 % period + 1
            };
            let parity = i as u64 % 2;
            rows.extend([[2 + parity, k, 0, n], [3 - parity, k, 0, 29]]);
            if i % 3 == 1 {
                rows.push([0, keys[i / 3], 0, 0]);
            }
        }
        let k = keys[2];
        rows.extend([
            [4, start, 0, CAP],
            [7, start, *keys.last().unwrap(), 2],
            [2, k, 0, CAP],
        ]);
        rows.extend([[3, k, 0, CAP]; 5]);
        rows.extend([[5, k, 7, CAP], [6, k, 7, 0]]);
        rows.extend(keys.iter().rev().map(|&who| [0, who, 0, 0]));
        send(rows);
    }
    send(vec![
        [3, 1, 0, 32],
        [2, 1, 0, 32],
        [2, 2, 0, 1024],
        [2, 3, 0, 9],
        [7, 1, 2, 64],
        [0, 1, 0, 0],
        [0, 2, 0, 0],
        [0, 3, 0, 0],
    ]);
    let mut rows = vec![];
    for op in (0..9).chain([MAX]) {
        for w in [0, 65535, 65536, MAX] {
            for a in [0, 1, 65535, 65536, MAX] {
                for n in [0, 1, 2, CAP, CAP + 1, MAX] {
                    rows.push([op, w, a, n]);
                }
            }
        }
    }
    send(rows);
    let keys = [
        0, 1, 2, 63, 64, 65, 127, 128, 255, 256, 1023, 1024, 32768, 65534, 65535,
    ];
    let mut seed = 9653u64;
    let mut rows = vec![];
    for op in [2, 3] {
        rows.extend(keys.map(|k| [op, k, 0, CAP]));
    }
    for _ in 0..8192 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let op = (seed >> 24) % 8;
        let w = keys[(seed >> 10) as usize % keys.len()];
        let a = if matches!(op, 1 | 5..=7) {
            keys[(seed >> 33) as usize % keys.len()]
        } else {
            0
        };
        let n = if matches!(op, 0 | 1 | 6) {
            0
        } else {
            (seed >> 13) % CAP + 1
        };
        rows.push([op, w, a, n]);
    }
    for i in keys {
        rows.extend([[0, i, 0, 0], [1, i, i, 0]]);
    }
    send(rows);
    let keys: Vec<u64> = (0..4096)
        .map(|i| u64::from(((i * 40503u32 + 65535) as u16).swap_bytes()))
        .collect();
    let mut rows = vec![];
    rows.extend(keys.iter().map(|&k| [2, k, 0, k % 511 + 22]));
    for (op, n) in [(5, 20), (6, 0)] {
        rows.extend(keys.iter().rev().map(|&k| [op, k, k, n]));
    }
    rows.extend(
        keys.iter()
            .enumerate()
            .map(|(i, &k)| [7, k, keys[(i + 4095) % 4096], 11]),
    );
    rows.extend(keys.iter().map(|&k| [0, k, 0, 0]));
    send(rows);
    send(vec![[2, 65535, 0, CAP]; 65536]);
    let mut rows = vec![];
    for op in [3, 5, 6, 0] {
        for i in 0..16384 {
            let k = i * 40503 % 65536;
            rows.push([
                op,
                k,
                if matches!(op, 5 | 6) { k } else { 0 },
                if matches!(op, 3 | 5) { CAP } else { 0 },
            ]);
        }
    }
    send(rows);
}

fn certify(f: &mut File, i: usize, events: &[Event], result: &Value) {
    let body = events
        .iter()
        .map(|[a, b, c, d]| format!("⟨{a},{b},{c},{d}⟩"))
        .collect::<Vec<_>>()
        .join(",");
    writeln!(
        f,
        "def e{i} : List Event := [{body}]\ndef r{i} : List Row := {result}"
    )
    .unwrap();
    writeln!(f,"theorem ok{i} : Certified e{i} r{i} := certify e{i} r{i} (by decide +kernel) (by decide +kernel)").unwrap();
    if i == 1 {
        for j in 0..11 {
            let mut altered = result.clone();
            altered[11][j] = json!(result[11][j].as_u64().unwrap() ^ 1);
            writeln!(
                f,
                "theorem reject{j} : (run {{}} e{i}).2 ≠ {altered} := by decide +kernel"
            )
            .unwrap();
        }
    }
}

pub(super) fn emit(c: &mut Channel, path: &str) -> Value {
    let mut f = File::create_new(path).unwrap();
    writeln!(f, "import Frame\nopen Book").unwrap();
    let (mut i, mut count) = (0, 0);
    examples(|events| {
        let got = c.call(&json!([38, events]));
        assert_eq!(got[0], 38);
        assert_eq!(got[1].as_array().unwrap().len(), events.len());
        certify(&mut f, i, &events, &got[1]);
        i += 1;
        count += events.len();
    });
    assert_eq!((i, count), (47, 486));
    json!({"v":1,"status":"source","frames":i,"events":count,"authority":[]})
}

pub(super) fn run(c: &mut Channel, dir: &str) -> Value {
    let driver = Path::new(dir).join("Reference.lean");
    File::create_new(&driver)
        .unwrap()
        .write_all(b"import Check\n")
        .unwrap();
    let mut lean = Channel::new(
        Command::new("lean")
            .args(["-DwarningAsError=true", "-R", dir, "--run"])
            .arg(driver),
    );
    let path = Path::new(dir).join("Instances.lean");
    let mut f = File::create_new(&path).unwrap();
    writeln!(f, "import Frame\nopen Book").unwrap();
    let (mut frames, mut count, mut ok, mut kernel_frames, mut kernel_events) = (0, 0, 0, 0, 0);
    let mut coverage = [[false; 2]; 8];
    let mut verify = |events: Vec<Event>, kernel: bool| {
        let frame = json!([38, events]);
        let got = c.call(&frame);
        assert_eq!(got[0], 38);
        let rows = got[1].as_array().unwrap();
        assert_eq!(rows.len(), events.len());
        assert!(lean.call(&frame) == got, "{frames}");
        for v in [6, 7] {
            assert!(c.call(&json!([38, v, events])) == got, "{frames} {v}");
        }
        for (e, r) in events.iter().zip(rows) {
            let r = r.as_array().unwrap();
            assert!(r.len() == 11 && r.iter().all(Value::is_u64));
            let status = r[0].as_u64().unwrap() as usize;
            assert!(status <= 1);
            ok += status;
            if e[0] < 8 {
                coverage[e[0] as usize][status] = true;
            }
        }
        if kernel {
            certify(&mut f, frames, &events, &got[1]);
            kernel_frames += 1;
            kernel_events += events.len();
        }
        count += events.len();
        frames += 1;
    };
    examples(|events| verify(events, true));
    extended(|events| verify(events, false));
    drop(f);
    lean.finish();
    assert_eq!(coverage, [[true; 2]; 8]);
    for (bad, err) in [
        (json!([]), json!([-1, 4, 0])),
        (json!(vec![[0; 4]; 65537]), json!([-1, 4, 65537])),
        (json!([[0, 0, 0, 0], [1, 2, 3]]), json!([-1, 27, 1])),
        (json!([[2, -1, 0, 1]]), json!([-1, 27, 0])),
    ] {
        for q in [json!([38, bad]), json!([38, 6, bad]), json!([38, 7, bad])] {
            assert_eq!(c.call(&q), err);
        }
    }
    assert_eq!(
        (frames, count, kernel_frames, kernel_events),
        (56, 182431, 47, 486)
    );
    assert!(
        std::fs::read(path).unwrap() == std::fs::read(INSTANCES).unwrap(),
        "ledger_source"
    );
    json!({"frames":frames,"events":count,"ok":ok,"failed":count-ok,"kernel_frames":kernel_frames,"kernel_events":kernel_events,"rejected":11,"compact":[6,7]})
}
