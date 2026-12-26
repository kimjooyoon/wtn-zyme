#[path = "../matched/fixture.rs"]
pub mod fixture;
mod image;
mod live;

use image::Layout;
use serde_json::{Value, from_value, json};
use std::env;
use wtn_zyme::{Agent, Fault, Plan, book::Event, compile, flow::Flow};

type Profile = [u8; 2];
type Case = (Vec<Vec<u64>>, Option<usize>);
type Input = Result<Vec<u64>, Fault>;

struct Trial {
    input: Vec<Input>,
    reject: Option<usize>,
}

#[derive(PartialEq, Eq, Debug)]
struct Trace {
    pulls: usize,
    calls: Vec<(usize, Event, Vec<u64>)>,
    verdict: Result<(Vec<u64>, Vec<u64>, usize, usize), Fault>,
}

impl Trial {
    fn new((rows, reject): &Case, mask: u8) -> Self {
        let mut input = vec![];
        for mut row in rows.clone() {
            if let [code, at] = row[..] {
                input.push(Err((code.try_into().unwrap(), at.try_into().unwrap())));
            } else {
                if matches!(mask, 4 | 8) && matches!(row.first(), Some(2 | 3)) {
                    row[0] = u64::from(mask.trailing_zeros());
                }
                input.push(Ok(row));
            }
        }
        Self {
            input,
            reject: *reject,
        }
    }

    fn run(&self, flow: &Flow, id: u8) -> Trace {
        let mut calls = vec![];
        let mut pulls = 0;
        let rows = self.input.iter().map(|x| {
            pulls += 1;
            x.as_deref().map_err(|f| *f)
        });
        let result = flow.execute(id, rows, |i, e, row| {
            calls.push((i, e.unwrap(), row.to_vec()));
            if self.reject == Some(i) {
                Err((91, 53))
            } else {
                Ok(())
            }
        });
        Trace {
            pulls,
            calls,
            verdict: result.map(|r| (r.state, r.last, r.consumed, r.emitted)),
        }
    }
}

struct Sample {
    profile: Profile,
    trials: Vec<(Trial, Trace)>,
    variants: Vec<u8>,
}

impl Sample {
    fn capture(profile: Profile, cases: &[Case], flow: &Flow) -> Self {
        let trials = cases
            .iter()
            .map(|data| {
                let trial = Trial::new(data, profile[0]);
                let trace = trial.run(flow, 0);
                (trial, trace)
            })
            .collect();
        let variants = flow.strategies();
        let extra = profile[1] % 2 == 1 && profile[0] & !12 == 0;
        assert_eq!(
            variants,
            (0..8).filter(|&v| v != 4 || extra).collect::<Vec<_>>()
        );
        Self {
            profile,
            trials,
            variants,
        }
    }

    fn compare(&self, flow: &Flow, v: u8) {
        assert_eq!(flow.strategies(), self.variants);
        for (trial, trace) in &self.trials {
            assert_eq!(&trial.run(flow, v), trace);
        }
    }

    fn evidence(&self, i: usize, layout: Layout) -> Value {
        let rows = self
            .trials
            .iter()
            .map(|(_, t)| json!([t.pulls, t.calls.len(), t.verdict.as_ref().err()]))
            .collect::<Vec<_>>();
        json!([
            i,
            layout.ids,
            layout.test,
            layout.arg,
            self.profile[0],
            self.profile[1],
            self.variants,
            rows
        ])
    }
}

fn main() {
    let scope: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let cases: Vec<Case> = from_value(scope["cases"].clone()).unwrap();
    let profiles: Vec<Profile> = from_value(scope["profiles"].clone()).unwrap();
    let tests: Vec<u8> = from_value(scope["contract"]["predicates"].clone()).unwrap();
    let (layouts, rejected) = image::enumerate(profiles[0], &tests);
    let mut agent = Agent::open(None).unwrap();
    let mut samples = vec![];
    let mut sources = vec![];
    let mut images = 0;
    let extended = env::args().nth(2).as_deref() == Some("1");
    let mut captures = vec![];
    for &test in &tests {
        for slot in 0..4 {
            let (plan, src, job, layout) = image::source(&mut agent, test, slot);
            for (j, &profile) in profiles.iter().enumerate() {
                let flow = image::canonical(&mut agent, &job, layout, profile);
                if samples.len() == j {
                    samples.push(Sample::capture(profile, &cases, &flow));
                }
                for &v in &samples[j].variants {
                    samples[j].compare(&flow, v);
                }
            }
            sources.push(fixture::packet(&plan, &src, &job));
        }
    }
    let mut executions = 0;
    for (i, &layout) in layouts.iter().enumerate() {
        let sample = &samples[i % samples.len()];
        for &v in &sample.variants {
            let flow = layout.load(sample.profile, v);
            if extended && v == 0 {
                captures.push(live::capture(layout, &flow.image(v).unwrap(), &tests));
            }
            sample.compare(&flow, v);
            images += 1;
        }
        executions += sample.trials.len() * sample.variants.len();
    }
    let summary = json!({"sources":sources.len(),"layouts":layouts.len(),"rejected_edges":rejected,
        "profiles":samples.len(),"traces":cases.len()*samples.len(),"images":images,
        "restored_runs":executions,"source_runs":samples.iter().map(|s|s.variants.len()*s.trials.len()*sources.len()).sum::<usize>()});
    assert_eq!(summary, scope["rust"]);
    let mut report = json!({"rust":summary});
    let selector = env::args().nth(1).unwrap_or_default();
    if !selector.is_empty() {
        let i: usize = selector.parse().unwrap();
        let Some(&layout) = layouts.get(i) else {
            std::process::exit(2)
        };
        report["selected"] = samples[i % samples.len()].evidence(i, layout);
    }
    if extended {
        assert_eq!(captures.len(), layouts.len());
        live::write(&sources, &captures, &samples);
    }
    println!("{report}");
}
