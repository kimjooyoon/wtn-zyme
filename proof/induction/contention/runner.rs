#[path = "../matched/fixture.rs"]
pub mod fixture;
mod live;
#[path = "../matched/transport.rs"]
mod transport;

use fixture::*;
use serde_json::{Value, from_value, json};
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Output,
};
use transport::{decode, prepare, requests, response, result, statements};
use wtn_zyme::{Agent, Plan, book::Event};

type Run = Vec<(usize, Event)>;
type Waves = Vec<Vec<usize>>;
type Slot = [u8; 2];
const MODES: [u8; 4] = [70, 72, 71, 73];

struct Suite {
    plan: Plan,
    agent: Agent,
    ids: Vec<u16>,
    access: Access,
}

struct Trial {
    prior: Vec<Event>,
    disk: Vec<Event>,
    winner: usize,
    slots: [Slot; 4],
    writes: [Capture; 2],
    reads: [View; 2],
}

impl Trial {
    fn observe(&self, i: usize) -> Value {
        let w = &self.writes[0];
        let early = self.reads.each_ref().map(|x| *x == w.old);
        json!([
            i,
            MODES[self.winner],
            self.slots,
            early,
            self.prior.len(),
            self.disk.len(),
            w.old.totals,
            w.new.totals
        ])
    }
}

fn snapshot(dir: &Path, log: &[Event], query: &str) -> Vec<u8> {
    let bytes = statements(log);
    let mut first = None;
    for mode in [71, 73] {
        let reply = response(prepare(dir, mode, None, query).wait_with_output().unwrap());
        if let Some(expected) = &first {
            assert_eq!(&reply, expected);
        }
        first = Some(reply);
        assert_eq!(
            fs::read(dir.join("market.deals")).unwrap(),
            bytes.as_bytes()
        );
    }
    first.unwrap()
}

struct Invocation<'a> {
    dir: &'a Path,
    prior: &'a [Event],
    access: Access,
    bodies: [String; 4],
}

impl Invocation<'_> {
    fn run(&self, guard: &File, waves: &Waves) -> ([Slot; 4], [Output; 4]) {
        let mut order: Vec<_> = waves.iter().flatten().copied().collect();
        order.sort_unstable();
        assert_eq!(order, [0, 1, 2, 3]);
        let mut slots = [[0; 2]; 4];
        let mut replies: [Option<Output>; 4] = std::array::from_fn(|_| None);
        let mut clock = 0;
        for wave in waves {
            assert!(!wave.is_empty());
            guard.lock().unwrap();
            let mut jobs = vec![];
            for &tag in wave {
                let auth = (tag < 2).then_some((self.prior, self.access));
                let child = prepare(self.dir, MODES[tag], auth, &self.bodies[tag]);
                jobs.push((tag, child));
            }
            for (tag, job) in &mut jobs {
                clock += 1;
                slots[*tag][0] = clock;
                drop(job.stdin.take().unwrap());
            }
            for (_, job) in &mut jobs {
                assert!(job.try_wait().unwrap().is_none());
            }
            guard.unlock().unwrap();
            for (tag, job) in jobs {
                replies[tag] = Some(job.wait_with_output().unwrap());
                clock += 1;
                slots[tag][1] = clock;
            }
        }
        assert_eq!(clock, 8);
        (slots, replies.map(Option::unwrap))
    }
}

impl Suite {
    fn run(&mut self, i: usize, runs: &[Run; 3], waves: &Waves) -> Trial {
        let dir = PathBuf::from(env::var_os("MATCH_ROOT").unwrap()).join(i.to_string());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("market.deals");
        let prior = if runs[0].is_empty() {
            vec![]
        } else {
            compiled(&self.plan, &runs[0]).1
        };
        let proposals = [
            compiled(&self.plan, &runs[1]),
            compiled(&self.plan, &runs[2]),
        ];
        assert_ne!(proposals[0].1, proposals[1].1);
        let mut eligible = vec![];
        for (_, ops) in &proposals {
            let full = [prior.as_slice(), ops].concat();
            let answer = self.agent.request(&json!([38, full])).unwrap();
            assert_eq!(answer[0], 38);
            assert_eq!(answer[1].as_array().unwrap().len(), full.len());
            assert!(answer[1].as_array().unwrap().iter().all(|r| r[0] == 1));
            eligible.push(full);
        }
        fs::write(&file, statements(&prior)).unwrap();
        let query = requests(&self.ids);
        let before = snapshot(&dir, &prior, &query);
        let initial = decode(&before, &prior, &self.ids, &mut self.agent);
        let call = Invocation {
            dir: &dir,
            prior: &prior,
            access: self.access,
            bodies: [
                statements(&proposals[0].1),
                statements(&proposals[1].1),
                query.clone(),
                query.clone(),
            ],
        };
        let guard = File::options().read(true).write(true).open(&file).unwrap();
        let (slots, [a, b, r, s]) = call.run(&guard, waves);
        let results = [result(a, &proposals[0].1).0, result(b, &proposals[1].1).0];
        let winner = match results {
            [None, Some((19, 0))] => 0,
            [Some((19, 0)), None] => 1,
            _ => panic!("{results:?}"),
        };
        let loser = 1 - winner;
        let disk = eligible.swap_remove(winner);
        assert_eq!(fs::read(&file).unwrap(), statements(&disk).as_bytes());
        let after = snapshot(&dir, &disk, &query);
        let final_view = decode(&after, &disk, &self.ids, &mut self.agent);
        assert_ne!(initial.fields, final_view.fields);
        let reads = [r, s].map(|o| {
            let bytes = response(o);
            let log = if bytes == before {
                &prior
            } else {
                assert_eq!(bytes, after);
                &disk
            };
            decode(&bytes, log, &self.ids, &mut self.agent)
        });
        let mut order = vec![winner, loser];
        for (j, x) in reads.iter().enumerate().rev() {
            if x == &initial {
                order.insert(0, j + 2);
            } else {
                assert_eq!(x, &final_view);
                order.push(j + 2);
            }
        }
        assert_eq!(order.len(), 4);
        let mut time = 0;
        for k in order {
            time = time.max(slots[k][0]);
            assert!(time < slots[k][1]);
        }
        let writes = [winner, loser].map(|index| {
            let first = index == winner;
            let (inputs, events) = proposals[index].clone();
            Capture {
                before: if first { prior.len() } else { disk.len() },
                version: prior.len(),
                access: self.access,
                inputs,
                events,
                fault: results[index],
                after: disk.len(),
                old: if first {
                    initial.clone()
                } else {
                    final_view.clone()
                },
                new: final_view.clone(),
            }
        });
        Trial {
            prior,
            disk,
            winner,
            slots,
            writes,
            reads,
        }
    }
}

fn main() {
    let shared: Value = serde_json::from_str(include_str!("../matched/scope.json")).unwrap();
    let scope: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    assert_eq!(scope["contract"]["tags"], json!(MODES));
    let mut agent = Agent::open(None).unwrap();
    let (plan, src, job) = program(&mut agent);
    let mut suite = Suite {
        plan,
        agent,
        access: from_value(shared["access"].clone()).unwrap(),
        ids: from_value(shared["ids"].clone()).unwrap(),
    };
    let cases: Vec<[Run; 3]> = from_value(scope["cases"].clone()).unwrap();
    let schedules: Vec<Waves> = from_value(scope["waves"].clone()).unwrap();
    assert_eq!(schedules.len(), 3);
    let mut trials = vec![];
    for case in &cases {
        for (j, waves) in schedules.iter().enumerate() {
            let trace = suite.run(trials.len(), case, waves);
            if j < 2 {
                assert_eq!(trace.winner, j);
                assert_eq!(trace.reads[j], trace.writes[0].old);
                assert_eq!(trace.reads[1 - j], trace.writes[0].new);
            } else {
                assert!(trace.slots.iter().all(|s| s[0] <= 4 && 4 < s[1]));
            }
            trials.push(trace);
        }
    }
    let n = trials.len();
    let summary = json!({"trials":n,"overlap":cases.len(),"writes":2*n,"added_batches":n,"stale":n,
        "snapshots":6*n,"balance_rows":6*n*suite.ids.len(),"events":trials.iter().flat_map(|t|&t.writes).map(|w|w.events.len()).sum::<usize>()});
    assert_eq!(summary, scope["rust"]);
    let mut report = json!({"rust":summary});
    let select = env::args().nth(1).unwrap_or_default();
    if !select.is_empty() {
        let i: usize = select.parse().unwrap();
        let Some(trace) = trials.get(i) else {
            std::process::exit(2)
        };
        report["selected"] = trace.observe(i);
    }
    if env::args().nth(2).as_deref() == Some("1") {
        live::write(&suite, &src, &job, &trials);
    }
    println!("{report}");
}
