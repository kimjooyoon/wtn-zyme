use super::*;
use std::cmp::Ordering;

const POLICY: &[u8] = include_bytes!("../../../received.edge.json");
const DATA: &[u8] = include_bytes!("../../../received.edge.cases.json");
const ADMISSION: &[u8] = include_bytes!("../../../received.earn.cases.json");

type Trial = (usize, usize, [u64; 4], [u64; 2]);

#[derive(Deserialize)]
struct Cases {
    env: String,
    trials: Vec<Trial>,
    expected: Value,
    expected_signs: [u64; 3],
}

fn wrap17(data: &[u8]) -> Vec<u8> {
    let mut frame = wrap(data);
    frame[6] = 17;
    frame
}

fn counts([n, first, start, step]: [u64; 4], earned: u64) -> [u64; 8] {
    let mut row = [17, first, n, earned, 0, 0, 0, 0];
    for i in 0..n {
        row[match earned.cmp(&(start + i * step)) {
            Ordering::Greater => 4,
            Ordering::Equal => 5,
            Ordering::Less => 6,
        }] += 1;
    }
    row
}

fn unpack(raw: &[u8]) -> [u64; 8] {
    assert_eq!(raw[..4], ((raw.len() - 4) as u32).to_le_bytes());
    rmp_serde::from_slice::<[u64; 8]>(&raw[4..]).unwrap()
}

#[derive(Default)]
struct Proof {
    rows: usize,
    selected: usize,
    signs: [u64; 3],
    digests: Vec<Value>,
    size: [usize; 5],
    samples: [[u64; 2]; 2],
}

struct Query<'a> {
    market: &'a Market<'a>,
    seed: &'a Seed,
    actor: usize,
    names: &'a [&'a str],
    series: [u64; 4],
    strict: bool,
}

impl Query<'_> {
    fn args(&self) -> Vec<&str> {
        let mut args = vec![".", "mcp"];
        if self.market.pinned.is_some() {
            args.extend(["--market-fds", "8", "9"]);
            if self.strict {
                args.extend(["--new-names", "1"]);
            }
        }
        args.extend(["--as", self.market.lab.actor(self.actor)]);
        args
    }

    fn rpc(&self, count: u64) -> Vec<u8> {
        let [_, first, start, step] = self.series;
        let who = self.market.lab.actor(self.actor);
        rpc((0..count).map(|i| {
            (
                first + i,
                "earnings",
                json!({"who":who,"ids":self.names,"summary":true,"cost":start+step*i}),
            )
        }))
    }

    fn frame(&self, mode: u8) -> Vec<u8> {
        let mut data = cost_check::payload(POLICY, self.seed, self.names, self.series);
        data.push(mode);
        wrap17(&data)
    }

    fn origin(&self, request: &[u8]) -> Vec<u8> {
        let who = self.market.lab.actor(self.actor);
        let args = [".", "mcp", "--as", who];
        let on_disk = Root::new(self.seed);
        let baseline = on_disk.query(&self.market.lab.wtn, &args, request);
        let expected = body(&baseline);
        assert_eq!(&on_disk.read(), self.seed);
        let dir = Root::new(self.seed);
        assert_eq!(
            body(&dir.query(self.market.linked, &args, request)),
            expected
        );
        assert_eq!(&dir.read(), self.seed);
        if let Some((file, _)) = &self.market.pinned {
            let dir = Root::new(self.seed);
            assert_eq!(body(&held(&dir, file, &self.args(), request)), expected);
            assert_eq!(&dir.read(), self.seed);
        }
        expected.to_vec()
    }

    fn run(&self, frame: &[u8]) -> Vec<u8> {
        let dir = Root::new(self.seed);
        let actual = held(
            &dir,
            &self.market.lab.program,
            &["3", &self.actor.to_string(), "1"],
            frame,
        );
        assert_eq!(&dir.read(), self.seed);
        actual
    }

    fn trial(&self, seen: &mut Proof, [earned, free]: [u64; 2], bench: bool) {
        let [n, first, start, step] = self.series;
        let rpc = self.rpc(n);
        let all = self.origin(&rpc);
        let rows: Vec<_> = all.split_inclusive(|b| *b == b'\n').collect();
        assert_eq!(rows.len(), n as usize);
        let mut signs = Vec::new();
        for (i, raw) in rows.iter().enumerate() {
            let row: Value = serde_json::from_slice(raw).unwrap();
            let value = &row["result"]["structuredContent"];
            let cost = start + step * i as u64;
            assert_eq!(row["id"], first + i as u64);
            assert_eq!(value["cost"], cost);
            assert_eq!(value["earned"], earned);
            assert_eq!(value["free"], free);
            assert_eq!(value["net"], earned + free);
            let margin = value["margin"].as_i64().unwrap();
            assert_eq!(margin, earned as i64 - cost as i64);
            signs.push(margin.signum());
        }
        let mut evidence = Vec::new();
        let mut selected = 0;
        for (i, sign) in signs.iter().enumerate() {
            let keep = match sign {
                1 => signs.get(i + 1) != Some(&1),
                0 => true,
                -1 => i == 0 || signs[i - 1] != -1,
                _ => unreachable!(),
            };
            if keep {
                evidence.extend_from_slice(rows[i]);
                selected += 1;
            }
        }
        assert!((1..=3).contains(&selected));
        let frame = self.frame(0);
        let summary = self.run(&frame);
        let answer = unpack(&summary);
        assert_eq!(rmp_serde::to_vec(&answer).unwrap(), summary[4..]);
        assert_eq!(answer, counts(self.series, earned));
        for (j, key) in [1, 0, -1].into_iter().enumerate() {
            seen.signs[j] += answer[j + 4];
            assert_eq!(
                answer[j + 4],
                signs.iter().filter(|&&x| x == key).count() as u64
            );
        }
        let witness = self.frame(1);
        let window = self.run(&witness);
        assert_eq!(window, evidence);
        let mut index = Vec::new();
        for (i, raw) in rows.iter().enumerate() {
            if bench || i == 0 || i == rows.len() / 2 || i + 1 == rows.len() {
                let single = self.frame(u8::try_from(i + 2).unwrap());
                let bytes = self.run(&single);
                assert_eq!(bytes, *raw);
                index.push([deals::hash(&single), deals::hash(&bytes)]);
            }
        }
        seen.rows += rows.len();
        seen.selected += selected + index.len();
        seen.digests.push(json!([
            self.actor,
            deals::hash(&rpc),
            deals::hash(&all),
            deals::hash(&frame),
            deals::hash(&summary),
            deals::hash(&witness),
            deals::hash(&window),
            index
        ]));
        if bench {
            let request = self.rpc(1);
            let size = request
                .split_inclusive(|b| *b == b'\n')
                .skip(2)
                .map(<[u8]>::len)
                .sum();
            seen.size = [
                size,
                rows[0].len(),
                frame.len(),
                summary.len(),
                window.len(),
            ];
            seen.samples = self.measure(&request, rows[0], &frame, &summary, answer);
        }
    }

    fn measure(
        &self,
        request: &[u8],
        baseline: &[u8],
        frame: &[u8],
        reply: &[u8],
        answer: [u64; 8],
    ) -> [[u64; 2]; 2] {
        let wt = self
            .market
            .pinned
            .as_ref()
            .map(|(p, _)| p.as_path())
            .unwrap_or(self.market.linked);
        let who = self.actor.to_string();
        let args = self.args();
        let inputs = [
            (wt, args.as_slice(), request),
            (
                self.market.lab.program.as_path(),
                &["3", who.as_str(), "1"][..],
                frame,
            ),
        ];
        let mut result = [[0; 2]; 2];
        for (i, field) in ["runs", "rss"].into_iter().enumerate() {
            let count = self.market.lab.cases["clock"][field].as_u64().unwrap() as usize;
            let mut samples = [vec![], vec![]];
            for round in 0..count {
                for side in [round % 2, 1 - round % 2] {
                    let dir = Root::new(self.seed);
                    let paths = NAMES.map(|name| dir.0.join(name));
                    let files = paths.each_ref().map(|p| Some(p.as_path()));
                    let (exe, argv, input) = inputs[side];
                    let (out, value) = timed(&dir, files, exe, argv, input, i == 1);
                    assert!(out.status.success() && (i == 1 || out.stderr.is_empty()));
                    let start = Instant::now();
                    let (data, observed) = if side == 0 {
                        let raw = body(&out.stdout);
                        let item: Value = serde_json::from_slice(raw).unwrap();
                        let earned = item["result"]["structuredContent"]["earned"]
                            .as_u64()
                            .unwrap();
                        (raw, counts(self.series, earned))
                    } else {
                        (out.stdout.as_slice(), unpack(&out.stdout))
                    };
                    let elapsed = start.elapsed().as_nanos() as u64;
                    assert_eq!(observed, answer);
                    assert_eq!(data, if side == 0 { baseline } else { reply });
                    assert_eq!(&dir.read(), self.seed);
                    assert!(value > 0);
                    samples[side].push(if i == 0 { value + elapsed } else { value });
                }
            }
            result[i] = samples.each_mut().map(|v| cost_check::median(v));
        }
        result
    }
}

fn reject(market: &Market<'_>, seed: &Seed, legacy: &str) -> usize {
    let mut count = 0;
    let mut fault = |frame: &[u8], code: u32, at: usize| {
        let dir = Root::new(seed);
        let paths = NAMES.map(|name| dir.0.join(name));
        let bad = pinned(
            &dir,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", "3", "1"],
            frame,
        );
        assert_eq!(bad.status.code(), Some(1), "{count}");
        assert!(bad.stdout.is_empty());
        assert_eq!(
            bad.stderr,
            format!("[-1,{code},{at}]\n").as_bytes(),
            "{count}"
        );
        assert_eq!(&dir.read(), seed);
        count += 1;
    };
    let spec = [128, 1, 0, 1];
    let packet = |ids: &[&str], trial: [u64; 4], mode: u8| {
        let mut bytes = cost_check::payload(POLICY, seed, ids, trial);
        bytes.push(mode);
        bytes
    };
    let base = packet(&[legacy], spec, 0);
    let valid = wrap17(&base);
    for (slot, at) in [(12, 2), (44, 0), (76, 1)] {
        let mut changed = valid.clone();
        changed[slot] ^= 1;
        fault(&changed, 31, at);
    }
    let mut wrong = valid.clone();
    wrong[6] = 16;
    fault(&wrong, 31, 2);
    for cut in [1, 2, 9, 17, 25] {
        fault(&wrap17(&base[..base.len() - cut]), 27, 0);
    }
    fault(&wrap17(&[base.as_slice(), &[0]].concat()), 27, 128);
    for (n, mode) in [(1, 3), (128, 130), (128, 255)] {
        fault(
            &wrap17(&packet(&[legacy], [n, 1, 0, u64::from(n > 1)], mode)),
            26,
            usize::from(mode) - 2,
        );
    }
    for (trial, code, at) in [
        ([0, 1, 0, 1], 4, 0),
        ([129, 1, 0, 1], 4, 0),
        ([1, 0, 0, 0], 26, 0),
        ([1, 1, 0, 1], 26, 0),
        ([2, 1, 0, 0], 26, 0),
        ([2, 1, 0, u64::MAX], 26, 1),
        ([128, (1 << 53) - 127, 0, 1], 26, 127),
        ([128, 1, 255_999_999_874, 1], 26, 127),
    ] {
        fault(&wrap17(&packet(&[legacy], trial, 2)), code, at);
    }
    let rejected: Value = serde_json::from_slice(ADMISSION).unwrap();
    let ids: Vec<Vec<u8>> = serde_json::from_value(rejected["rejected"].clone()).unwrap();
    for key in ids {
        let mut bytes = packet(&["A"], spec, 1);
        bytes[100..102].copy_from_slice(&(key.len() as u16).to_le_bytes());
        bytes.splice(102..103, key);
        fault(&wrap17(&bytes), 26, 0);
    }
    for name in ["A", legacy] {
        let mut bytes = packet(&[name], spec, 1);
        bytes[101] ^= 0x80;
        fault(&wrap17(&bytes), 26, 0);
    }
    fault(&wrap17(&packet(&[&format!("X{legacy}")], spec, 1)), 26, 0);
    fault(&wrap17(&packet(&[legacy, legacy], spec, 1)), 26, 1);
    let unbound = Root::new(seed);
    let (bad, _) = unbound.run(&market.lab.program, &["3", "3"], &valid, false);
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert_eq!(bad.stderr, b"[-1,18,0]\n");
    assert_eq!(&unbound.read(), seed);
    count + 1
}

pub(super) fn check(
    market: &Market<'_>,
    history: &[Seed; 5],
    mixed: &Seed,
    names: &[&str],
    legacy: &str,
) -> Value {
    let cases: Cases = serde_json::from_slice(DATA).unwrap();
    let strict = match env::var(&cases.env) {
        Ok(v) if v == "1" && market.pinned.is_some() => true,
        Err(env::VarError::NotPresent) => false,
        _ => panic!(),
    };
    let mut seen = Proof::default();
    let replay = [legacy, names[3], "absent"];
    for (i, &(tag, actor, series, credit)) in cases.trials.iter().enumerate() {
        let (seed, ids) = if tag == history.len() {
            (mixed, replay.as_slice())
        } else {
            (&history[tag], names)
        };
        let task = Query {
            market,
            seed,
            actor,
            names: ids,
            series,
            strict,
        };
        task.trial(&mut seen, credit, i == 0);
    }
    let faults = reject(market, mixed, legacy);
    let digest = deals::hash(&serde_json::to_vec(&seen.digests).unwrap());
    let mut record = json!([seen.digests.len(), seen.rows, seen.selected, faults, digest]);
    assert_eq!(record, cases.expected);
    assert_eq!(seen.signs, cases.expected_signs);
    record.as_array_mut().unwrap().extend([
        json!(u8::from(strict)),
        json!(seen.size),
        json!(seen.samples[0]),
        json!(seen.samples[1]),
    ]);
    record
}
