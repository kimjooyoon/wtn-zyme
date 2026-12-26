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

#[derive(Default)]
struct Case {
    id: usize,
    session: Session,
    handles: Vec<Arc<Plan>>,
    schedules: Vec<(usize, Arc<Prepared>)>,
    gate: Option<Barrier>,
    history: Vec<String>,
    states: Vec<View>,
    events: Vec<String>,
    event_count: usize,
    captures: Vec<usize>,
    publications: Vec<bool>,
    witness: Option<(u64, u64)>,
    clock: u128,
}

impl Case {
    fn new(id: usize) -> Self {
        Self {
            id,
            ..Default::default()
        }
    }

    fn handle(&self, p: &Arc<Plan>) -> usize {
        self.handles
            .iter()
            .position(|old| Arc::ptr_eq(old, p))
            .unwrap()
    }

    fn issue(&mut self, p: Arc<Plan>) -> usize {
        if let Some(i) = self.handles.iter().position(|old| Arc::ptr_eq(old, &p)) {
            return i;
        }
        self.handles.push(p);
        self.handles.len() - 1
    }

    fn cut(&mut self) {
        let state = self.session.daemon.core().lock();
        let mut slots = vec![];
        for e in &state.plans {
            let n = self.handle(&e.plan);
            let ready = e.ready.as_ref().map_or(0, |arc| {
                let (origin, _) = self
                    .schedules
                    .iter()
                    .find(|(_, v)| Arc::ptr_eq(v, arc))
                    .unwrap();
                assert_eq!(*origin, n);
                1
            });
            slots.push((n, e.calls, ready, e.bytes));
        }
        assert!(slots.len() <= LIMIT && state.bytes() <= MAX_BYTES);
        let pending = if self.gate.is_some() {
            self.schedules.last().unwrap().0 + 1
        } else {
            0
        };
        self.states
            .push((self.handles.len(), pending, state.bytes(), slots));
        assert!(!self.events.is_empty());
        self.event_count += self.events.len();
        self.history.push(format!("[{}]", self.events.join(",")));
        self.events.clear();
    }

    fn path(&self) -> String {
        format!("(parts{}.take {}).flatten", self.id, self.states.len())
    }

    fn open(&mut self, src: &[u8], reserve: usize, kind: Kind) -> usize {
        let p = self
            .session
            .daemon
            .build(kind, src, || {
                let mut plan = compile(src)?;
                plan.graph.code.reserve_exact(reserve);
                Ok(plan)
            })
            .unwrap();
        let tag = match kind {
            Kind::Source => "source",
            Kind::Inferred => "inferred",
            _ => unreachable!(),
        };
        let cost = src.len() + p.graph.code.capacity() * 64 + p.graph.roots.capacity() * 48 + 512;
        {
            let state = self.session.daemon.core().lock();
            let matching = state
                .plans
                .iter()
                .filter(|entry| entry.kind == kind && entry.key.as_ref() == src)
                .collect::<Vec<_>>();
            assert_eq!(matching.len(), usize::from(cost <= MAX_BYTES));
            if let Some(entry) = matching.first() {
                assert!(Arc::ptr_eq(&p, &entry.plan));
                assert_eq!(cost, entry.bytes);
            }
        }
        let id = self.issue(p);
        self.events
            .push(format!(".build ⟨.{tag},{src:?}⟩ {cost} {}", self.clock));
        id
    }

    fn start(&mut self, n: usize, via: Option<u64>) {
        assert!(self.gate.is_none());
        let gate = Barrier::arm();
        for j in 0..2 {
            if let Some(epoch) = via {
                self.session.request(&json!([9, epoch, [[17]]])).unwrap();
            } else {
                self.session.daemon.kernel(&self.handles[n]).unwrap();
            }
            self.events.push(format!(".kernel {n} {}", self.clock));
            if j == 0 {
                self.cut();
            }
        }
        let (captured, schedule) = gate.wait.recv_timeout(TIMEOUT).unwrap();
        assert!(Arc::ptr_eq(&captured, &self.handles[n]));
        self.captures.push(n);
        self.schedules.push((n, schedule));
        self.gate = Some(gate);
        self.events.push(".start".into());
        self.cut();
    }

    fn finish(&mut self, expect: bool) {
        self.gate.take().unwrap().release();
        let (id, schedule) = self.schedules.last().unwrap();
        let installed = self.session.daemon.core().lock().plans.iter().any(|e| {
            Arc::ptr_eq(&self.handles[*id], &e.plan)
                && e.ready.as_ref().is_some_and(|r| Arc::ptr_eq(r, schedule))
        });
        assert_eq!(installed, expect);
        self.publications.push(installed);
        self.events.push(".finish true".into());
        self.cut();
    }

    fn expire(&mut self) {
        let d = self.session.daemon.core().clone();
        let t = {
            let s = d.lock();
            assert_eq!(s.plans.len(), 1);
            s.plans[0].last
        };
        for delta in [TTL - Duration::from_nanos(1), TTL] {
            d.lock().prune(t + delta, TTL);
            self.clock = delta.as_nanos();
            self.events.push(format!(".reap {}", self.clock));
            self.cut();
        }
        assert!(d.lock().plans.is_empty());
    }

    fn save(&self, e: &mut Evidence, offset: usize) {
        let id = self.id;
        assert!(self.events.is_empty() && self.gate.is_none());
        e.text.insert_str(
            offset,
            &format!(
                "def parts{id} : List (List Event) := [{}]\n",
                self.history.join(",")
            ),
        );
        e.fact(
            format!("trace{id}"),
            format!(
                "observations {{}} parts{id} = {:?} := by decide +kernel",
                self.states
            ),
        );
        e.cuts += self.states.len();
        let events = self.event_count;
        e.events += events;
        e.jobs += self.captures.len();
        e.ready += self.publications.iter().filter(|&&x| x).count();
        let stats = self.session.daemon.stats();
        e.reports.push(json!({"id":id,"events":events,"cuts":self.states.len(),"prepared":self.captures,"installed":self.publications,"stats":stats,"difference":self.witness}));
    }
}

impl Case {
    fn counterexample(&mut self, e: &mut Evidence, b: usize) {
        assert_eq!(self.states.last().unwrap().3[0].0, b);
        let p = &self.handles[b];
        let prepared = &self.schedules.last().unwrap().1;
        let good = p.kernel().unwrap().apply(&[17]).unwrap()[0];
        let bad = prepared.bind(p).apply(&[17]).unwrap()[0];
        assert_eq!((good, bad), (162, 75));
        self.witness = Some((good, bad));
        let id = self.id;
        let path = self.path();
        writeln!(
            e.text,
            "def crossed{id} := run {{}} {path}\ndef ticket{id} : Ticket := ⟨{b},k1⟩"
        )
        .unwrap();
        e.fact(
            format!("owner{id}"),
            format!("Holds crossed{id}.history ticket{id} := by unfold Holds; decide +kernel"),
        );
        e.fact(format!("wrong{id}"),format!("Reuse.bad (selectPlan program (wrongSlot crossed{id}) ticket{id}) [17] = some [{bad}] ∧ Reuse.bad (program k1) [17] = some [{good}] := by decide +kernel"));
        e.fact(format!("rejected{id}"),format!("¬ Sound (wrongSlot crossed{id}) ∧ Reuse.scalar (selectPlan program (wrongSlot crossed{id}) ticket{id}) (fun _ => 0) (Lanes.lookup [17]) ≠ Zyme.invoke q1 (Lanes.lookup [17]) ∧ Reuse.scalar (selectPlan program (publish crossed{id} true) ticket{id}) (fun _ => 0) = Zyme.invoke q1 := detect (s := crossed{id}) (table := program) (t := ticket{id}) (args := [17]) (trace empty {path}) owner{id} cert1 wrong{id}.2 (by rw [wrong{id}.1]; decide +kernel)"));
        e.counterexamples += 1;
    }

    fn exercise(&mut self, e: &mut Evidence, n: usize, program: usize, hot: bool) {
        let path = self.path();
        let p = &self.handles[n];
        assert_eq!(
            p.artifact(),
            compile(&e.packets[program]).unwrap().artifact()
        );
        let before = self.session.daemon.stats()[7];
        let mut kernel = self.session.daemon.kernel(p).unwrap();
        assert_eq!(self.session.daemon.stats()[7], before + u64::from(hot));
        for size in [3usize, 64, 129] {
            let mut input = (0..size as u64).map(|x| 17 + x).collect::<Vec<_>>();
            let fault = match size {
                64 => Some(1),
                129 => Some(128),
                _ => None,
            };
            if let Some(j) = fault {
                input[j] = u64::MAX;
            }
            let old = (0..size as u64).map(|j| 10001 + j).collect::<Vec<_>>();
            let mut output = old.clone();
            let mut expected = old.clone();
            for (j, x) in input.iter().enumerate() {
                match p.eval_with(&[*x], &[]) {
                    Ok(values) => expected[j] = values[0][1].as_u64().unwrap(),
                    Err((7, _)) => {
                        assert_eq!(fault, Some(j));
                        break;
                    }
                    Err(err) => panic!("{err:?}"),
                }
            }
            assert_eq!(
                kernel.batch(&input, &mut output),
                fault.map_or(Ok(()), |j| Err((7, j)))
            );
            assert_eq!(output, expected);
            e.batches += 1;
            e.faults += usize::from(fault.is_some());
            let args = input.into_iter().map(|x| vec![x]).collect::<Vec<_>>();
            e.sample(&path, n, program, &args, &old, &output, fault);
        }
        self.events.push(format!(".kernel {n} {}", self.clock));
        self.cut();
    }

    fn edit(&mut self, e: &mut Evidence, src: &[u8]) {
        assert_eq!(
            self.session.request(&json!([0, src])).unwrap(),
            json!([0, 1, [], 1])
        );
        let p = self.session.current();
        let a = self.issue(p);
        let cost = self.session.daemon.stats()[3];
        self.events.push(format!(".build k0 {cost} 0"));
        assert_eq!(
            self.session.request(&json!([1, 1, [], [17]])).unwrap(),
            json!([1, 2, [[0, 75]]])
        );
        self.events.push(".touch 0 0".into());
        self.cut();
        self.start(a, Some(2));
        assert_eq!(self.session.request(&json!([6, 2, 1, 5, 1])), Err((4, 33)));
        assert!(matches!(
            self.session.request(&json!([6, 2, 1, u64::MAX, 33])),
            Err((7, _))
        ));
        assert!(Arc::ptr_eq(&self.session.current(), &self.handles[a]));
        assert_eq!(
            self.session.request(&json!([6, 2, 1, 5, 33])).unwrap(),
            json!([6, 3, 33, [[0, 162]]])
        );
        let b = self.issue(self.session.current());
        assert_ne!(a, b);
        self.events.push(".detached k1".into());
        self.cut();
        self.finish(true);
        assert_eq!(self.session.request(&json!([9, 2, [[17]]])), Err((14, 0)));
        self.exercise(e, b, 1, false);
        assert_eq!(
            self.session.request(&json!([9, 3, [[17]]])).unwrap(),
            json!([9, 3, [[162]]])
        );
        self.events.push(format!(".kernel {b} 0"));
        self.cut();
        assert_eq!(
            self.session.request(&json!([0, src])).unwrap(),
            json!([0, 4, [], 1])
        );
        assert!(Arc::ptr_eq(&self.session.current(), &self.handles[a]));
        self.events.push(format!(".build k0 {cost} 0"));
        self.cut();
        assert_eq!(
            self.session.request(&json!([9, 4, [[17]]])).unwrap(),
            json!([9, 4, [[75]]])
        );
        self.events.push(format!(".kernel {a} 0"));
        self.cut();
        self.exercise(e, a, 0, true);
    }

    fn scenario(&mut self, e: &mut Evidence) {
        let src = e.packets[0].clone();
        let other = e.packets[1].clone();
        if self.id == 5 {
            self.edit(e, &src);
            return;
        }
        let growth = if self.id == 4 { 10000 } else { 0 };
        let a = self.open(&src, growth, Kind::Source);
        self.cut();
        self.start(a, None);
        let b = match self.id {
            0 => {
                let b = self.open(&other, 0, Kind::Source);
                self.session.daemon.touch(&self.handles[a]);
                self.events.push(format!(".touch {a} 0"));
                self.cut();
                self.counterexample(e, b);
                b
            }
            1 | 2 => {
                self.expire();
                let b = self.open(if self.id == 1 { &src } else { &other }, 0, Kind::Source);
                assert_ne!(a, b);
                self.cut();
                if self.id == 2 {
                    self.counterexample(e, b);
                }
                b
            }
            3 => {
                let b = self.open(&other, 0, Kind::Source);
                for j in 0..14 {
                    self.open(&[10, 0, 128 + j, 44, 48], 0, Kind::Source);
                }
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], LIMIT as u64);
                assert_eq!(self.session.daemon.stats()[9], 0);
                self.open(&[10, 0, 177, 44, 48], 0, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[9], 1);
                assert_eq!(self.open(&other, 0, Kind::Source), b);
                self.cut();
                b
            }
            4 => {
                assert!(self.session.daemon.stats()[3] > MAX_BYTES as u64 / 2);
                let b = self.open(&other, growth, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], 1);
                assert_eq!(self.session.daemon.stats()[9], 1);
                b
            }
            6 => {
                for kind in [Kind::Image, Kind::Graph, Kind::Inferred] {
                    assert!(matches!(
                        self.session.daemon.build(kind, &src, || Err((27, 9))),
                        Err((27, 9))
                    ));
                }
                let alias = self.open(&src, 0, Kind::Inferred);
                assert_ne!(alias, a);
                let b = self.open(&other, 17000, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], 2);
                self.finish(true);
                let before = self.session.daemon.stats()[7];
                self.session.daemon.kernel(&self.handles[alias]).unwrap();
                assert_eq!(self.session.daemon.stats()[7], before);
                self.events.push(format!(".kernel {alias} 0"));
                self.cut();
                self.exercise(e, a, 0, true);
                self.exercise(e, b, 1, false);
                return;
            }
            _ => unreachable!(),
        };
        self.finish(self.id == 0);
        if self.id == 1 {
            self.start(b, None);
            self.finish(true);
            self.exercise(e, b, 0, true);
        } else {
            self.exercise(e, b, 1, false);
        }
        self.exercise(e, a, 0, self.id == 0);
    }
}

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
