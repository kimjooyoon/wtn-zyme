use super::*;
#[path = "cost_check.rs"]
mod cost_check;
#[path = "earn_check.rs"]
mod earn_check;
#[path = "edge_check.rs"]
mod edge_check;
#[path = "route_check.rs"]
pub(crate) mod route;

const CASES: &[u8] = include_bytes!("../../../received.reorder.json");
const BOUND: &[u8] = include_bytes!("../../../received.bound.json");

#[derive(Deserialize)]
struct Scenario {
    v: u8,
    env: [String; 2],
    again: [(String, String); 2],
    added: [u64; 2],
    states: [[u64; 3]; 5],
    delivered: [usize; 5],
    roles: [usize; 4],
    pair: Vec<[Option<usize>; 2]>,
    credit: Value,
    expected: Value,
}

struct Market<'a> {
    lab: &'a Lab,
    linked: &'a Path,
    pinned: Option<(PathBuf, String)>,
    spec: &'a Format,
    cases: Scenario,
}

fn candidate(keys: &[String; 2]) -> Option<(PathBuf, String)> {
    match (env::var_os(&keys[0]), env::var_os(&keys[1])) {
        (None, None) => None,
        (Some(p), Some(hash)) => {
            let file = PathBuf::from(p);
            assert!(file.is_absolute() && file.is_file());
            let stamp = fingerprint(&file);
            assert_eq!(stamp, hash.to_str().unwrap());
            Some((file, stamp))
        }
        _ => panic!(),
    }
}

fn pinned(
    dir: &Root,
    files: [Option<&Path>; 2],
    program: &Path,
    args: &[&str],
    input: &[u8],
) -> Output {
    timed(dir, files, program, args, input, false).0
}

fn timed(
    dir: &Root,
    files: [Option<&Path>; 2],
    program: &Path,
    args: &[&str],
    input: &[u8],
    peak: bool,
) -> (Output, u64) {
    let script = match files {
        [Some(_), Some(_)] => r#"exec 8<"$1" 9<"$2"; shift 2; exec "$@""#,
        [None, Some(_)] => r#"exec 8<&- 9<"$2"; shift 2; exec "$@""#,
        [Some(_), None] => r#"exec 8<"$1" 9<&-; shift 2; exec "$@""#,
        [None, None] => r#"exec 8<&- 9<&-; shift 2; exec "$@""#,
    };
    let [a, b] = files.map(|f| f.map(|path| path.to_str().unwrap()).unwrap_or(""));
    let mut argv = vec!["-ec", script, "0", a, b, program.to_str().unwrap()];
    argv.extend_from_slice(args);
    dir.run(Path::new("/bin/sh"), &argv, input, peak)
}

fn held(dir: &Root, program: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    let names = NAMES.map(|k| dir.0.join(k));
    let files = names.each_ref().map(|p| Some(p.as_path()));
    let result = pinned(dir, files, program, args, input);
    assert!(
        result.status.success() && result.stderr.is_empty(),
        "{:?}",
        result.stderr
    );
    result.stdout
}

#[derive(Default)]
struct Evidence {
    replies: Vec<Value>,
    transactions: Vec<Value>,
    errors: [usize; 2],
    bytes: usize,
    rows: usize,
}

impl Market<'_> {
    fn play(&self, first: &Seed, seen: &mut Evidence) -> [Seed; 5] {
        let source = Root::new(first);
        let public = Root::new(first);
        let buyer = self.lab.actor(2);
        let maker = self.lab.actor(3);
        let order = &self.lab.host["order"];
        let mut record = |who: &str, method: &str, args: Value, ok: bool| {
            let before = source.read();
            let packet = rpc([(1, method, args)]);
            let argv = [".", "mcp", "--as", who];
            let earlier = source.query(&self.lab.wtn, &argv, &packet);
            let later = public.query(self.linked, &argv, &packet);
            let response = body(&earlier);
            assert_eq!(response, body(&later));
            let rows = lines(response);
            assert_eq!(rows.len(), 1);
            assert!(rows[0].get("error").is_none());
            assert_eq!(rows[0]["result"]["isError"] == true, !ok);
            let next = source.read();
            assert_eq!(next, public.read());
            assert_eq!(next[0], before[0]);
            assert!(next[1].starts_with(&before[1]));
            assert_eq!(next[1] != before[1], ok);
            seen.transactions.push(json!([
                deals::hash(&packet),
                deals::hash(response),
                deals::hash(&next[1])
            ]));
        };
        let request = |id: &str| json!({"id":id,"reward":order[3],"rules":order[4]});
        let [(second, two), (third, three)] = &self.cases.again;
        record(buyer, "want", request(second), true);
        record(maker, "give", json!({"id":second,"text":two}), true);
        record(maker, "give", json!({"id":second,"text":two}), false);
        let delivered = source.read();
        let mut top_up = |n: u64| {
            record(buyer, "want", request(third), false);
            let line = format!("deposit {buyer} {n}");
            source.add(&self.lab.wtn, &line);
            public.add(self.linked, &line);
            assert_eq!(source.read(), public.read());
            source.read()
        };
        let short = top_up(self.cases.added[0]);
        let enough = top_up(self.cases.added[1]);
        record(buyer, "want", request(third), true);
        record(maker, "give", json!({"id":third,"text":order[5]}), false);
        record(maker, "give", json!({"id":third,"text":three}), true);
        record(buyer, "want", request(third), false);
        [first.clone(), delivered, short, enough, source.read()]
    }

    fn reject(&self, seed: &Seed, wire: &[u8], request: &[u8], seen: &mut Evidence) {
        let source = Root::new(seed);
        let copy = Root::new(seed);
        let names = [
            source.0.join(NAMES[0]),
            source.0.join(NAMES[1]),
            copy.0.join(NAMES[0]),
            copy.0.join(NAMES[1]),
        ];
        let spec: Value = serde_json::from_slice(BOUND).unwrap();
        for tuple in &self.cases.pair {
            let files = tuple.map(|side| side.map(|i| names[i].as_path()));
            let kind = usize::from(files.contains(&None));
            let entry = &spec["faults"][kind];
            let out = pinned(&source, files, &self.lab.program, &["3", "2", "1"], wire);
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(out.stderr, format!("{}\n", entry[1]).as_bytes());
            if let Some((peer, _)) = &self.pinned {
                let denied = pinned(
                    &source,
                    files,
                    peer,
                    &[
                        ".",
                        "mcp",
                        "--market-fds",
                        "8",
                        "9",
                        "--as",
                        self.lab.actor(2),
                    ],
                    request,
                );
                assert_eq!(denied.status.code(), Some(1));
                assert!(denied.stdout.is_empty());
                let fault: Value = serde_json::from_slice(&denied.stderr).unwrap();
                assert_eq!(fault["error"], entry[0]);
                assert_eq!(fault["outcome"], spec["outcome"]);
                assert_eq!(fault["retry_payment"], spec["retry_payment"]);
                assert_eq!(fault["_links"]["reconnect"]["by"], "host");
            }
            assert_eq!(&source.read(), seed);
            assert_eq!(&copy.read(), seed);
            seen.errors[kind] += 1;
        }
    }

    fn read(&self, tag: usize, seed: &Seed, seen: &mut Evidence) {
        let order = &self.lab.host["order"];
        let question = self.lab.host["questions"][0][0].as_str().unwrap();
        let [(second, two), (third, three)] = &self.cases.again;
        let purchases = [
            (order[0].as_str().unwrap(), order[6].as_str().unwrap()),
            (second.as_str(), two.as_str()),
            (third.as_str(), three.as_str()),
        ];
        let mut list = vec![(0, question)];
        for (id, _) in purchases {
            list.extend([(2, id), (1, id)]);
        }
        let wire = frame(seed, &list);
        let input = self.spec.request(&list, true);
        let buyer = self.lab.actor(2);
        let maker = self.lab.actor(3);
        let audit = Root::new(seed);
        let balance = checked(audit.mcp(
            self.linked,
            "--as",
            buyer,
            "balances",
            json!({"people":[buyer,maker]}),
        ));
        let sums = checked(audit.mcp(self.linked, "--as", buyer, "audit", json!({})));
        assert_eq!(sums["adds_up"], true);
        let [paid, earned, fees] = self.cases.states[tag];
        assert_eq!(balance["accounts"][buyer]["earned"], paid);
        assert_eq!(balance["accounts"][maker]["earned"], earned);
        assert_eq!(sums["places"]["fees"], fees);
        assert_eq!(&audit.read(), seed);
        for actor in self.cases.roles {
            let who = self.lab.actor(actor);
            let public = Root::new(seed);
            let raw = public.query(self.linked, &[".", "mcp", "--as", who], &input);
            let answer = body(&raw);
            assert_eq!(&public.read(), seed);
            if let Some((peer, _)) = &self.pinned {
                let authority = Root::new(seed);
                let guarded = held(
                    &authority,
                    peer,
                    &[".", "mcp", "--market-fds", "8", "9", "--as", who],
                    &input,
                );
                assert_eq!(body(&guarded), answer);
                assert_eq!(&authority.read(), seed);
            }
            let dir = Root::new(seed);
            let result = held(
                &dir,
                &self.lab.program,
                &["3", &actor.to_string(), "1"],
                &wire,
            );
            assert_eq!(result, answer);
            assert_eq!(&dir.read(), seed);
            assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
            let rows = lines(&result);
            assert_eq!(rows.len(), list.len());
            if actor == 2 {
                let status = &rows[0]["result"]["structuredContent"];
                assert_eq!(status["status"], "received");
                assert_eq!(status["net"], self.lab.host["expected"]["paid"][1]);
            } else {
                assert_eq!(rows[0]["result"]["isError"], true);
            }
            for (i, (id, text)) in purchases.into_iter().enumerate() {
                let claim = &rows[1 + 2 * i]["result"];
                let read = &rows[2 + 2 * i]["result"];
                if i >= self.cases.delivered[tag] {
                    assert_eq!(claim["isError"], true);
                    assert_eq!(read["isError"], true);
                    assert!(read.get("structuredContent").is_none());
                } else {
                    let terms = &claim["structuredContent"];
                    assert_eq!(terms["claim"], id);
                    assert_eq!(terms["phase"], "paid");
                    assert_eq!(terms["paid"]["gross"], order[3]);
                    if matches!(actor, 2 | 3) {
                        assert_eq!(read["structuredContent"]["value"], text);
                    } else {
                        let facts = &read["structuredContent"];
                        assert_eq!(read["isError"], true);
                        assert_eq!(facts["refusal"], "not_paid");
                        assert!(facts.get("value").is_none());
                        assert_eq!(facts["sha256"], deals::hash(text.as_bytes()));
                    }
                }
            }
            seen.rows += rows.len();
            seen.bytes += answer.len();
            seen.replies
                .push(json!([tag, actor, deals::hash(&wire), deals::hash(answer)]));
        }
        if tag + 1 == self.cases.states.len() {
            self.reject(seed, &wire, &input, seen);
        }
    }
}

pub(super) fn check(run: &Run<'_>, first: &Seed, mixed: &Seed) -> Value {
    let cases: Scenario = serde_json::from_slice(CASES).unwrap();
    let spec: Value = serde_json::from_slice(BOUND).unwrap();
    assert_eq!(spec["read"], cases.v);
    assert_eq!(spec["wire"][1], deals::hash(FORMAT));
    let market = Market {
        lab: run.lab,
        linked: &run.lab.linked.as_ref().unwrap().0,
        pinned: candidate(&cases.env),
        spec: &run.spec,
        cases,
    };
    let mut seen = Evidence::default();
    let history = market.play(first, &mut seen);
    for (i, seed) in history.iter().enumerate() {
        market.read(i, seed, &mut seen);
    }
    let digest = deals::hash(&serde_json::to_vec(&(&seen.transactions, &seen.replies)).unwrap());
    let record = json!({"transactions":seen.transactions.len(),"states":market.cases.states.len(),
        "rows":seen.rows,"bytes":seen.bytes,"faults":seen.errors,"sha256":digest});
    assert_eq!(record, market.cases.expected);
    let earnings = earn_check::check(run, &market, &history, mixed);
    let peer = market.pinned.map(|(path, hash)| {
        assert_eq!(fingerprint(&path), hash);
        hash
    });
    json!({"earnings":earnings,"checks":record,"bound":peer,"credit":market.cases.credit,"sha256":deals::hash(BOUND)})
}
