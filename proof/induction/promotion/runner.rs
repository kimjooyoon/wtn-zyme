use super::{Arc, Duration, Kind, LIMIT, MAX_BYTES, Mutex, Plan, Prepared, TTL};
use crate::{Agent, Session, compile};
use serde_json::{Value, from_value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write,
    fs,
    sync::mpsc,
};

type Capture = (Arc<Plan>, Arc<Prepared>);
type View = (usize, usize, usize, Vec<(usize, u8, usize, usize)>);
type Label = (u64, u64, u64, u64, u64, Vec<u64>);
type Rows = Vec<Vec<u64>>;
const TIMEOUT: Duration = Duration::from_secs(60);

struct Hook {
    offer: mpsc::Sender<Capture>,
    resume: mpsc::Receiver<()>,
    done: mpsc::Sender<()>,
}
static HOOK: Mutex<Option<Hook>> = Mutex::new(None);

pub(super) fn captured(p: &Arc<Plan>, schedule: &Option<Arc<Prepared>>) {
    let guard = HOOK.lock().unwrap();
    let gate = guard.as_ref().unwrap();
    gate.offer
        .send((p.clone(), schedule.clone().unwrap()))
        .unwrap();
    gate.resume.recv_timeout(TIMEOUT).unwrap();
}

pub(super) fn published() {
    HOOK.lock().unwrap().take().unwrap().done.send(()).unwrap();
}

struct Barrier {
    wait: mpsc::Receiver<Capture>,
    resume: mpsc::Sender<()>,
    done: mpsc::Receiver<()>,
}

impl Barrier {
    fn arm() -> Self {
        let (offer, wait) = mpsc::channel();
        let (resume, rx) = mpsc::channel();
        let (done, ack) = mpsc::channel();
        let hook = Hook {
            offer,
            resume: rx,
            done,
        };
        assert!(HOOK.lock().unwrap().replace(hook).is_none());
        Self {
            wait,
            resume,
            done: ack,
        }
    }
    fn release(self) {
        self.resume.send(()).unwrap();
        self.done.recv_timeout(TIMEOUT).unwrap();
    }
}

#[derive(Default)]
struct Evidence {
    text: String,
    facts: BTreeSet<String>,
    reports: Vec<Value>,
    packets: Vec<Vec<u8>>,
    inputs: BTreeMap<(usize, usize), String>,
    samples: usize,
    batches: usize,
    faults: usize,
    counterexamples: usize,
    cuts: usize,
    events: usize,
    jobs: usize,
    ready: usize,
}

impl Evidence {
    fn fact(&mut self, name: String, decl: String) {
        assert!(self.facts.insert(name.clone()));
        writeln!(self.text, "theorem {name} : {decl}").unwrap();
    }

    fn packet(&mut self, bias: u64) {
        let id = self.packets.len();
        let mut job = vec![vec![10, 0], vec![1, bias], vec![44, 0, 1]];
        for i in 3..33 {
            job.push(vec![32, i - 1, 1]);
        }
        job.push(vec![48, 32]);
        let mut agent = Agent::open(None).unwrap();
        let result = agent.request(&json!([19, [1, 0, [], job]])).unwrap();
        let src: Vec<u8> = from_value(result[1].clone()).unwrap();
        assert_eq!(result, json!([19, src, 1, [], 0, []]));
        let p = compile(&src).unwrap();
        let artifact = p.artifact();
        let dag = p.graph();
        assert_eq!(
            agent.request(&json!([12, src])).unwrap(),
            json!([12, artifact])
        );
        assert_eq!(agent.request(&json!([4, src])).unwrap(), json!([4, dag]));
        let code: Rows = from_value(artifact[2].clone()).unwrap();
        let roots: Rows = from_value(artifact[3].clone()).unwrap();
        let graph: Vec<Label> = from_value(dag[2].clone()).unwrap();
        let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
        assert_eq!(artifact, json!([4, [], code, roots, [], dag]));
        assert_eq!(dag, json!([1, 0, graph, sinks]));
        assert_eq!(code.len(), 33);
        assert_eq!(code[1], [1, bias, 0]);
        writeln!(
            self.text,
            "def q{id} : Zyme.Packet := ⟨{job:?},{src:?},1,{code:?},{roots:?},{graph:?},{sinks:?}⟩"
        )
        .unwrap();
        writeln!(self.text, "def k{id} : Key := ⟨.source,{src:?}⟩").unwrap();
        self.packets.push(src);
    }

    fn open() -> Self {
        let mut e = Self {
            text: "import PromotionProof\nnamespace Promotion\nlocal instance : DecidableEq (List Slot) := inferInstance\n".into(),
            ..Default::default()
        };
        e.packet(2);
        e.packet(5);
        writeln!(e.text,"def program : Table := fun k => if k = k0 then Reuse.layout (Lanes.plan q0) else if k = k1 then Reuse.layout (Lanes.plan q1) else ⟨0,[]⟩").unwrap();
        for j in 0..2 {
            e.fact(format!("cert{j}"),format!("Reuse.Certificate q{j} (program k{j}) := Reuse.certify (by decide +kernel) (by decide +kernel) (by decide +kernel)"));
        }
        e
    }

    fn sample(
        &mut self,
        state: &str,
        ticket: usize,
        program: usize,
        xs: &[Vec<u64>],
        old: &[u64],
        got: &[u64],
        fault: Option<usize>,
    ) {
        let n = self.samples;
        let parts = xs.chunks_exact(64);
        let tail = parts.remainder();
        let groups = parts.collect::<Vec<_>>();
        let err = fault.map_or_else(|| "none".into(), |j| format!("some {j}"));
        let size = xs.len();
        let key = (program, size);
        let data = format!("⟨{groups:?},{tail:?},{old:?},{got:?},{err}⟩");
        let name = format!("sample{program}_{size}");
        let check = format!("checked{program}_{size}");
        if let Some(previous) = self.inputs.get(&key) {
            assert_eq!(previous, &data);
        } else {
            writeln!(self.text, "def {name} : Lanes.Sample := {data}").unwrap();
            self.fact(
                check.clone(),
                format!("Lanes.matchesSample q{program} {name} = true := by decide +kernel"),
            );
            self.inputs.insert(key, data);
        }
        self.fact(format!("answer{n}"),format!("∀ b wide, Lanes.answer {name} (Reuse.batch (selectPlan program (run {{}} {state}) ⟨{ticket},k{program}⟩) b wide 0 ({name}.groups.map Lanes.load) ({name}.tail.map Lanes.lookup)) := actual (path := {state}) (t := ⟨{ticket},k{program}⟩) (table := program) (by unfold Holds; decide +kernel) cert{program} {check}"));
        self.samples += 1;
    }

    fn conclude(mut self) -> Value {
        let root = "proof/induction/promotion";
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(format!("{root}/scope.json")).unwrap())
                .unwrap();
        let live = self.facts.len();
        let units = ["Resident", "Occupancy", "Ownership", "PromotionProof"];
        assert_eq!(manifest["kernel"].as_object().unwrap().len(), units.len());
        for unit in units {
            let source = fs::read_to_string(format!("{root}/{unit}.lean")).unwrap();
            let names = source
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|s| s.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(manifest["kernel"][unit], json!(names));
            for name in names {
                assert!(name.chars().all(|x| x.is_ascii_alphanumeric() || x == '_'));
                assert!(self.facts.insert(name.into()));
            }
        }
        let audit = self
            .facts
            .iter()
            .map(|n| format!("``Promotion.{n}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.text, "run_cmd Lanes.audit [{audit}]\nend Promotion").unwrap();
        fs::write(env::var_os("PROMOTION_CASES").unwrap(), self.text).unwrap();
        assert_eq!(self.reports.len(), 7);
        assert_eq!(self.counterexamples, 2);
        assert_eq!((self.jobs, self.ready), (8, 4));
        let counts = json!({
            "packet":self.packets.len(),
            "trace":self.reports.len(),
            "sample":self.inputs.len(),
            "answer":self.samples,
            "negative":self.counterexamples * 3
        });
        assert_eq!(manifest["differential"]["live"], counts);
        assert_eq!(
            live as u64,
            counts
                .as_object()
                .unwrap()
                .values()
                .map(|v| v.as_u64().unwrap())
                .sum::<u64>()
        );
        assert_eq!(self.inputs.len(), 6);
        assert_eq!((self.samples, self.batches, self.faults), (42, 42, 28));
        assert_eq!((self.events, self.cuts), (87, 62));
        assert!(HOOK.lock().unwrap().is_none());
        let mut report = json!({"v":1,"scope":"promotion","kernel":{"theorems":self.facts.len(),"live":live,"packets":self.packets.len(),"samples":self.samples,"counterexamples":self.counterexamples},
            "rust":{"traces":self.reports.len(),"events":self.events,"checkpoints":self.cuts,"preparations":self.jobs,"installed":self.ready,"batches":self.batches,"faults":self.faults}});
        let index = env::args().nth(1).unwrap_or_default();
        if !index.is_empty() {
            report["evidence"] = self.reports[index.parse::<usize>().unwrap()].clone();
        }
        report
    }
}

include!("runner/cases.rs");
include!("runner/promotion.rs");
pub(crate) fn run() -> Value {
    assert_eq!(
        (LIMIT, MAX_BYTES, TTL.as_nanos()),
        (16, 1048576, 3600000000000)
    );
    let mut e = Evidence::open();
    for id in 0..7 {
        let mut case = Case::new(id);
        let offset = e.text.len();
        case.scenario(&mut e);
        case.save(&mut e, offset);
    }
    e.conclude()
}
