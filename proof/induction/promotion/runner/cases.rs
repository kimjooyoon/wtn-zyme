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
