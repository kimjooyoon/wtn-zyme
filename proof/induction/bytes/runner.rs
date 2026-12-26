use serde_json::{Value, from_value, json};
use std::{
    collections::BTreeSet,
    env,
    fs::File,
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

fn wrap(body: &[u8]) -> Vec<u8> {
    assert!(body.len() < 1 << 24);
    let mut packet = (body.len() as u32).to_le_bytes().to_vec();
    packet.extend(body);
    packet
}

fn id(mode: bool) -> u8 {
    67 + u8::from(mode)
}

fn message(mode: bool, k: usize, declared: u32, data: &[u8]) -> Vec<u8> {
    let marker = match k {
        1 => 196,
        2 => 197,
        4 => 198,
        _ => unreachable!(),
    };
    assert!(u64::from(declared) < 1u64 << (8 * k));
    let mut body = vec![147, 51, id(mode), marker];
    body.extend(&declared.to_be_bytes()[4 - k..]);
    body.extend(data);
    wrap(&body)
}

fn packet(mode: bool, k: usize, data: &[u8]) -> Vec<u8> {
    message(mode, k, u32::try_from(data.len()).unwrap(), data)
}

fn words(xs: &[u64]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn group(mode: bool, e: u64, a: u64, entries: &[(u64, u8)]) -> Vec<u8> {
    let mut out = u32::try_from(entries.len()).unwrap().to_le_bytes().to_vec();
    if mode {
        out.extend(words(&[e, a]));
    }
    for (amount, proof) in entries {
        out.extend(amount.to_le_bytes());
        out.push(*proof);
    }
    out
}

fn ok(mode: bool, xs: &[u64]) -> Vec<u8> {
    packet(mode, 4, &words(xs))
}
fn fault(code: i64, at: usize) -> Vec<u8> {
    wrap(&rmp_serde::to_vec(&(-1i8, code, at)).unwrap())
}

struct Session {
    child: Child,
    frames: usize,
    rows: Vec<String>,
}

impl Session {
    fn open() -> Self {
        let child = Command::new(env::var_os("ZYME").unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            child,
            frames: 0,
            rows: Vec::new(),
        }
    }

    fn send(&mut self, input: &[u8]) -> Vec<u8> {
        let tx = self.child.stdin.as_mut().unwrap();
        tx.write_all(input).unwrap();
        tx.flush().unwrap();
        let rx = self.child.stdout.as_mut().unwrap();
        let mut prefix = [0; 4];
        rx.read_exact(&mut prefix).unwrap();
        let n = u32::from_le_bytes(prefix) as usize;
        assert!((1..1 << 24).contains(&n));
        let mut reply = prefix.to_vec();
        reply.resize(n + 4, 0);
        rx.read_exact(&mut reply[4..]).unwrap();
        self.frames += 1;
        reply
    }

    fn check(&mut self, request: Vec<u8>, expected: Vec<u8>, record: bool) {
        let reply = self.send(&request);
        if reply != expected {
            let offset = reply
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap_or(reply.len().min(expected.len()));
            panic!(
                "{}",
                json!([self.frames, offset, reply.get(offset), expected.get(offset)])
            );
        }
        if record {
            assert_eq!(&request[4..6], &[147, 51]);
            let mode = request[6] == 68;
            assert_eq!(request[6], id(mode));
            self.rows.push(format!("⟨{mode},{request:?},{reply:?}⟩"));
        }
    }

    fn finish(mut self) -> usize {
        drop(self.child.stdin.take());
        let mut trailing = Vec::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut trailing)
            .unwrap();
        assert!(trailing.is_empty() && self.child.wait().unwrap().success());
        self.frames
    }
}

fn headers(a: &mut Session, mode: bool) {
    let p = [147, 51, id(mode)];
    a.check(wrap(&p), fault(13, 3), true);
    a.check(wrap(&[p[0], p[1], p[2], 0x90]), fault(13, 3), true);
    for k in [1, 2, 4] {
        let empty = packet(mode, k, &[]);
        a.check(empty.clone(), ok(mode, &[]), true);
        for n in 0..k {
            a.check(wrap(&empty[4..8 + n]), fault(13, 3), n + 1 == k);
        }
        let max = match k {
            1 => 255,
            2 => 65535,
            _ => u32::MAX,
        };
        for (len, actual) in [(0, 1), (3, 4), (9, 8), (max, 2)] {
            a.check(
                message(mode, k, len, &vec![0; actual]),
                fault(13, 4 + k + actual.min(len as usize)),
                len == 3 || len == max,
            );
        }
    }
}

fn cuts(a: &mut Session, mode: bool) -> usize {
    let records = [
        (group(mode, 0, 0, &[]), vec![0, 0, 0, 0, 1, 0, 0]),
        (
            group(mode, 3, 10, &[(4, 0), (5, 1)]),
            vec![9, 4, 10, 3, 1, 7, 2],
        ),
        (
            group(mode, 0, 1, &[(1, 0), (1, 1), (1, 0)]),
            vec![3, 2, 1, 4, 0, 0, 0],
        ),
    ];
    let mut prior = Vec::new();
    let mut output = Vec::new();
    let mut count = 0;
    for (i, (data, reply)) in records.iter().enumerate() {
        for n in 1..data.len() {
            let mut broken = prior.clone();
            broken.extend(&data[..n]);
            for k in [1, 2, 4] {
                a.check(
                    packet(mode, k, &broken),
                    fault(9, i),
                    k == 1 && n + 1 == data.len(),
                );
                count += 1;
            }
        }
        prior.extend(data);
        output.extend_from_slice(&reply[..if mode { 7 } else { 2 }]);
        for k in [1, 2, 4] {
            a.check(
                packet(mode, k, &prior),
                ok(mode, &output),
                i == 1 || (i == 0 && k == 1),
            );
        }
    }
    count
}

fn precedence(a: &mut Session, mode: bool) {
    let m = u64::MAX;
    let mut pending = group(mode, 0, 0, &[(0, 2), (1, 0)]);
    let end = pending.pop().unwrap();
    a.check(packet(mode, 2, &pending), fault(9, 0), true);
    pending.push(end);
    a.check(packet(mode, 2, &pending), fault(27, 0), true);
    let mut big = group(mode, 0, 0, &[(5, 0)]);
    big[..4].copy_from_slice(&1u32.to_be_bytes());
    a.check(packet(mode, 4, &big), fault(9, 0), true);
    big[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    a.check(packet(mode, 4, &big), fault(9, 0), true);
    for (items, error) in [
        (vec![(m, 1), (1, 1), (0, 2)], 7),
        (vec![(m, 1), (0, 2), (1, 1)], 27),
    ] {
        let mut payload = group(mode, 0, 0, &[]);
        payload.extend(group(mode, 0, 0, &items));
        payload.extend([1, 2, 3]);
        a.check(packet(mode, 1, &payload), fault(error, 1), true);
    }
    let data = group(mode, m, m, &[(m, 1)]);
    let expected = if mode {
        vec![m, 0, m, 0, 1, 0, m]
    } else {
        vec![m, 0]
    };
    a.check(packet(mode, 4, &data), ok(mode, &expected), true);
    let short = group(mode, 1, 0, &[]);
    a.check(
        packet(mode, 2, &short),
        if mode { fault(7, 0) } else { ok(mode, &[0, 0]) },
        true,
    );
}

fn boundaries(a: &mut Session, mode: bool) {
    for i in [127, 128, 255, 256, 65535, 65536] {
        let mut data = vec![0; i * if mode { 20 } else { 4 }];
        data.push(1);
        a.check(packet(mode, 4, &data), fault(9, i), false);
        data.pop();
        data.extend(group(mode, 0, 0, &[(1, 255)]));
        a.check(packet(mode, 4, &data), fault(27, i), false);
    }
    for n in [27, 28, 29, 255, 256, 7280, 7281, 7282, 65535, 65536] {
        let mut entries = vec![(0, 1); n];
        entries[0] = (7, 0);
        entries[n - 1] = (9, 1);
        let data = group(mode, 4, 13, &entries);
        let k = if data.len() <= 255 {
            1
        } else if data.len() <= 65535 {
            2
        } else {
            4
        };
        let values = if mode {
            vec![16, 7, 13, 10, 0, 0, 0]
        } else {
            vec![16, 7]
        };
        a.check(packet(mode, k, &data), ok(mode, &values), false);
    }
    let (n, width, step) = if mode {
        (299592, 56, 20)
    } else {
        (1048575, 16, 4)
    };
    let mut payload = vec![0; n * step];
    payload.push(0);
    a.check(packet(mode, 4, &payload), fault(9, n), false);
    payload.extend(vec![0; step - 1]);
    a.check(packet(mode, 4, &payload), fault(4, (n + 1) * width), false);
}

fn ledger(a: &mut Session) -> usize {
    let examples = [
        [7u64, 3, 9, 4],
        [1, 14, 15, 0],
        [10, 4, 4, 4],
        [999999999, 1, 1000000000, 123],
    ];
    for [free, earned, cost, stake] in examples {
        let events = [
            [3, 7, 0, free],
            [2, 7, 0, earned],
            [0, 7, 0, 0],
            [5, 7, 2, cost],
            [1, 7, 2, 0],
        ];
        let answer = a.send(&wrap(&rmp_serde::to_vec(&json!([38, events])).unwrap()));
        let value: Value = rmp_serde::from_slice(&answer[4..]).unwrap();
        assert_eq!(value[0], 38);
        let rows: Vec<[u64; 11]> = from_value(value[1].clone()).unwrap();
        assert_eq!(rows.len(), 5);
        let (prior, later) = (rows[2], rows[4]);
        assert_eq!(prior, [1, free, earned, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(rows[3], later);
        assert_eq!((later[0], later[3]), (1, 1));
        assert_eq!(later[1] + later[4], prior[1]);
        assert_eq!(later[2] + later[5], prior[2]);
        assert_eq!(later[4] + later[5], cost);
        let has = prior[1] + prior[2];
        let input = group(true, prior[2], has, &[(stake, 0), (cost - stake, 1)]);
        let out = [
            cost,
            stake,
            has,
            (cost + stake).saturating_sub(has),
            1,
            later[4],
            later[5],
        ];
        a.check(packet(true, 4, &input), ok(true, &out), true);
    }
    examples.len()
}

fn write_cases(rows: &[String]) -> usize {
    let live = format!(
        "import ByteProof\nnamespace Octets\ndef samples : List Witness := [\n{}\n]\ntheorem recorded_all : samples.all recorded = true := by decide +kernel\ntheorem actual_paths : ∀ x ∈ samples, Match x := verified recorded_all\n",
        rows.join(",\n")
    );
    let manifests: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let modules = [
        ("Octets", include_str!("Octets.lean")),
        ("GroupCodec", include_str!("GroupCodec.lean")),
        ("Segments", include_str!("Segments.lean")),
        ("Output", include_str!("Output.lean")),
        ("Envelope", include_str!("Envelope.lean")),
        ("Exchange", include_str!("Exchange.lean")),
        ("Faults", include_str!("Faults.lean")),
        ("ByteProof", include_str!("ByteProof.lean")),
        ("LiveBytes", live.as_str()),
    ];
    assert_eq!(
        manifests["kernel"].as_object().unwrap().len(),
        modules.len()
    );
    let mut names = BTreeSet::new();
    for (module, text) in modules {
        let items = text
            .lines()
            .filter_map(|l| l.strip_prefix("theorem "))
            .map(|s| s.split_ascii_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(manifests["kernel"][module], json!(items));
        for item in items {
            assert!(item.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            assert!(names.insert(format!("``Octets.{item}")));
        }
    }
    let names = names.into_iter().collect::<Vec<_>>();
    let mut file = File::create(env::var_os("BYTE_CASES").unwrap()).unwrap();
    writeln!(
        file,
        "{live}run_cmd Snapshot.inspectProofs [{}]\nend Octets",
        names.join(",")
    )
    .unwrap();
    names.len()
}

fn main() {
    let mut s = Session::open();
    let mut truncated = 0;
    for mode in [false, true] {
        headers(&mut s, mode);
        truncated += cuts(&mut s, mode);
        precedence(&mut s, mode);
        boundaries(&mut s, mode);
    }
    let ledgers = ledger(&mut s);
    let captures = s.rows.len();
    let proofs = write_cases(&s.rows);
    let frames = s.finish();
    println!(
        "{}",
        json!({"v":1,"scope":"bytes","frames":frames,"proofs":proofs,
        "observations":captures,"cuts":truncated,"ledgers":ledgers})
    );
}
