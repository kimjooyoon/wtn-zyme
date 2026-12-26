use super::*;

const POLICY: &[u8] = include_bytes!("../../../received.cost.json");
const DATA: &[u8] = include_bytes!("../../../received.cost.cases.json");

#[derive(Deserialize)]
struct Cases {
    actor: usize,
    trials: Vec<[u64; 4]>,
    targets: [u64; 4],
    expected: Value,
}

fn packet(seed: &Seed, ids: &[&str], trial: [u64; 4]) -> Vec<u8> {
    assert!(ids.iter().all(|id| id.is_ascii()));
    let mut result = wrap(&payload(POLICY, seed, ids, trial));
    result[6] = 16;
    result
}

pub(super) fn payload(
    policy: &[u8],
    seed: &Seed,
    ids: &[&str],
    [n, base, cost, step]: [u64; 4],
) -> Vec<u8> {
    let mut data = [hash(policy), hash(&seed[0]), hash(&seed[1])].concat();
    data.extend((n as u16).to_le_bytes());
    data.extend((ids.len() as u16).to_le_bytes());
    for key in ids {
        let legacy = u16::from(!key.is_ascii()) << 15;
        data.extend((legacy | key.len() as u16).to_le_bytes());
        data.extend(key.as_bytes());
    }
    data.extend(base.to_le_bytes());
    data.extend(cost.to_le_bytes());
    data.extend(step.to_le_bytes());
    data
}

pub(super) fn median(samples: &mut [u64]) -> u64 {
    assert_eq!(samples.len() % 2, 1);
    samples.sort_unstable();
    samples[samples.len() / 2]
}

pub(super) fn measure(
    market: &Market<'_>,
    seed: &Seed,
    actor: usize,
    request: &[u8],
    frame: &[u8],
    expected: &[u8],
) -> [[u64; 2]; 2] {
    measure_channel(market, seed, actor, request, frame, expected, false)
}

pub(super) fn measure_channel(
    market: &Market<'_>,
    seed: &Seed,
    actor: usize,
    request: &[u8],
    frame: &[u8],
    expected: &[u8],
    buyer: bool,
) -> [[u64; 2]; 2] {
    let who = market.lab.actor(actor);
    let index = actor.to_string();
    let ordinary = [".", "mcp", "--as", who];
    let guarded = [".", "mcp", "--market-fds", "8", "9", "--as", who];
    let limited = [
        ".",
        "mcp",
        "--market-fds",
        "8",
        "9",
        "--ledger-buyer",
        who,
        "0",
    ];
    let (wt, args) = match &market.pinned {
        Some((peer, _)) if buyer => (peer.as_path(), limited.as_slice()),
        None if buyer => panic!(),
        Some((peer, _)) => (peer.as_path(), guarded.as_slice()),
        None => (market.linked, ordinary.as_slice()),
    };
    let setups = [
        (wt, args, request),
        (
            market.lab.program.as_path(),
            &["3", index.as_str(), "1"][..],
            frame,
        ),
    ];
    series(market, seed, setups, expected, None).medians
}

#[derive(Default)]
pub(super) struct Series {
    pub(super) medians: [[u64; 2]; 2],
    pub(super) samples: [Vec<[u64; 3]>; 2],
    pub(super) idle: Vec<[u64; 3]>,
}

pub(super) fn series(
    market: &Market<'_>,
    seed: &Seed,
    setups: [(&Path, &[&str], &[u8]); 2],
    expected: &[u8],
    control: Option<(&[u8], &Path)>,
) -> Series {
    let mut series = Series::default();
    for (i, field) in ["runs", "rss"].into_iter().enumerate() {
        let count = market.lab.cases["clock"][field].as_u64().unwrap() as usize;
        let mut samples = [vec![], vec![]];
        for cycle in 0..count {
            let mut row = [(cycle % 2) as u64, 0, 0];
            let mut idle = row;
            for (at, side) in [cycle % 2, 1 - cycle % 2].into_iter().enumerate() {
                let (exe, params, bytes) = setups[side];
                let run = |program: &Path| {
                    let dir = Root::new(seed);
                    let names = NAMES.map(|k| dir.0.join(k));
                    let files = names.each_ref().map(|p| Some(p.as_path()));
                    let (out, value) = timed(&dir, files, program, params, bytes, i == 1);
                    assert!(out.status.success() && out.stderr.is_empty() && value > 0);
                    assert_eq!(&dir.read(), seed);
                    (out, value)
                };
                if let (1, Some((_, program))) = (i, control) {
                    let (out, launch) = run(program);
                    assert!(out.stdout.is_empty());
                    idle[at + 1] = launch;
                }
                let (out, value) = run(exe);
                let raw = if side == 0 {
                    if let Some((reference, _)) = control {
                        assert_eq!(out.stdout, reference);
                    }
                    body(&out.stdout)
                } else {
                    out.stdout.as_slice()
                };
                assert_eq!(raw, expected);
                samples[side].push(value);
                row[at + 1] = value;
            }
            series.samples[i].push(row);
            if i == 1 && control.is_some() {
                series.idle.push(idle);
            }
        }
        series.medians[i] = samples.each_mut().map(|v| median(v));
    }
    series
}

pub(super) fn check(market: &Market<'_>, seed: &Seed, names: &[&str]) -> Value {
    let cases: Cases = serde_json::from_slice(DATA).unwrap();
    let who = market.lab.actor(cases.actor);
    let mut counts = [0usize; 2];
    let mut hashes = Vec::new();
    let mut metrics = Value::Null;
    for (tag, &trial) in cases.trials.iter().enumerate() {
        let [n, first, start, step] = trial;
        let frame = packet(seed, names, trial);
        let request = rpc((0..n).map(|i| {
            (
                first + i,
                "earnings",
                json!({"who":who,"ids":names,"summary":true,"cost":start+step*i}),
            )
        }));
        let dir = Root::new(seed);
        let result = held(
            &dir,
            &market.lab.program,
            &["3", &cases.actor.to_string(), "1"],
            &frame,
        );
        assert_eq!(&dir.read(), seed);
        for origin in [&market.lab.wtn, market.linked] {
            let wtn = Root::new(seed);
            let original = wtn.query(origin, &[".", "mcp", "--as", who], &request);
            assert_eq!(body(&original), result);
            assert_eq!(&wtn.read(), seed);
        }
        if let Some((host, _)) = &market.pinned {
            let wtn = Root::new(seed);
            let raw = held(
                &wtn,
                host,
                &[".", "mcp", "--market-fds", "8", "9", "--as", who],
                &request,
            );
            assert_eq!(body(&raw), result);
            assert_eq!(&wtn.read(), seed);
        }
        let records = lines(&result);
        assert_eq!(records.len(), n as usize);
        let earned = market.cases.states.last().unwrap()[1];
        for (i, row) in records.iter().enumerate() {
            let cost = start + step * i as u64;
            assert_eq!(row["id"], first + i as u64);
            let item = &row["result"]["structuredContent"];
            assert_eq!(item["earned"], earned);
            assert_eq!(item["cost"], cost);
            assert_eq!(item["margin"], earned as i64 - cost as i64);
        }
        counts[0] += records.len();
        counts[1] += result.len();
        hashes.push([
            deals::hash(&request),
            deals::hash(&frame),
            deals::hash(&result),
        ]);
        if tag == 0 {
            let rpc_bytes: usize = request
                .split_inclusive(|&b| b == b'\n')
                .skip(2)
                .map(<[u8]>::len)
                .sum();
            let [ns, rss] = measure(market, seed, cases.actor, &request, &frame, &result);
            let [speed, memory, calls, volume] = cases.targets;
            let met = [
                ns[0] / ns[1] >= speed,
                rss[0] / rss[1] >= memory,
                n >= calls,
                rpc_bytes as u64 / frame.len() as u64 >= volume,
            ];
            assert!(met[2] && met[3]);
            metrics =
                json!({"ns":ns,"rss":rss,"size":[n,rpc_bytes,frame.len(),result.len()],"met":met});
        }
    }
    let record = json!({"rows":counts[0],"bytes":counts[1],"sha256":deals::hash(&serde_json::to_vec(&hashes).unwrap())});
    assert_eq!(record, cases.expected);
    json!({"checks":record,"metrics":metrics})
}
