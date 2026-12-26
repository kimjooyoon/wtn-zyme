#[derive(Default)]
struct State {
    plans: VecDeque<Entry>,
    proofs: VecDeque<(Box<str>, Instant)>,
    running: bool,
    stop: bool,
    held: Option<(u32, IssueLock, Instant)>,
    hits: u64,
    cold: u64,
    used: u64,
    expired: u64,
    evicted: u64,
}

impl State {
    fn prune(&mut self, now: Instant, ttl: Duration) {
        if self
            .held
            .as_ref()
            .is_some_and(|e| now.saturating_duration_since(e.2) >= ttl)
        {
            self.held = None;
        }
        let before = self.plans.len() + self.proofs.len();
        self.plans
            .retain(|e| now.saturating_duration_since(e.last) < ttl);
        self.proofs
            .retain(|(_, t)| now.saturating_duration_since(*t) < ttl);
        self.expired += (before - self.plans.len() - self.proofs.len()) as u64;
    }

    fn oldest(&self) -> Option<Instant> {
        self.plans
            .front()
            .map(|p| p.last)
            .into_iter()
            .chain(self.proofs.front().map(|p| p.1))
            .chain(self.held.as_ref().map(|p| p.2))
            .min()
    }

    fn bytes(&self) -> usize {
        self.plans.iter().map(|e| e.bytes).sum()
    }

    fn touch(&mut self, i: usize) -> &mut Entry {
        let mut e = self.plans.remove(i).unwrap();
        e.last = Instant::now();
        self.plans.push_back(e);
        self.plans.back_mut().unwrap()
    }
}

struct Core {
    state: Mutex<State>,
    wake: Condvar,
    ttl: Duration,
}

impl Core {
    fn lock(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        if state
            .oldest()
            .is_some_and(|t| now.saturating_duration_since(t) >= self.ttl)
        {
            state.prune(now, self.ttl);
        }
        state
    }

    fn start(self: &Arc<Self>, state: &mut State) {
        if !state.running {
            let core = self.clone();
            state.running = thread::Builder::new()
                .name("zyme".into())
                .stack_size(256 * 1024)
                .spawn(move || core.work())
                .is_ok();
            if !state.running {
                state.plans.clear();
                state.proofs.clear();
            }
        }
    }

    fn work(&self) {
        let mut s = self.state.lock().unwrap();
        while !s.stop {
            let now = Instant::now();
            s.prune(now, self.ttl);
            if let Some(e) = s.plans.iter_mut().find(|e| e.calls == 2) {
                e.calls = 3;
                let p = e.plan.clone();
                drop(s);
                let schedule = p.prepare().ok().map(Arc::new);
                s = self.lock();
                if let Some(e) = s.plans.iter_mut().find(|e| Arc::ptr_eq(&e.plan, &p)) {
                    e.ready = schedule;
                }
                continue;
            }
            let Some(first) = s.oldest() else { break };
            let left = self
                .ttl
                .saturating_sub(now.saturating_duration_since(first));
            s = self.wake.wait_timeout(s, left).unwrap().0;
        }
        s.running = false;
    }
}
