use crate::{Plan, R, kernel::Prepared};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
    thread,
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(3600);
const LIMIT: usize = 16;
const MAX_KEY: usize = 32768;
const MAX_NODES: usize = 2048;
const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Source,
    Graph,
    Image,
    Inferred,
}

struct Entry {
    kind: Kind,
    key: Box<[u8]>,
    plan: Arc<Plan>,
    last: Instant,
    calls: u8,
    ready: Option<Arc<Prepared>>,
    bytes: usize,
}

pub(crate) struct IssueLock(pub(crate) std::fs::File);

impl Drop for IssueLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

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

#[derive(Default)]
pub(crate) struct Daemon(OnceLock<Arc<Core>>);

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(c) = self.0.get() {
            let mut s = c.state.lock().unwrap();
            s.stop = true;
            s.held = None;
            c.wake.notify_one();
        }
    }
}

impl Daemon {
    fn core(&self) -> &Arc<Core> {
        self.0.get_or_init(|| {
            Arc::new(Core {
                state: Mutex::default(),
                wake: Condvar::new(),
                ttl: TTL,
            })
        })
    }

    pub(crate) fn build(
        &self,
        kind: Kind,
        key: &[u8],
        build: impl FnOnce() -> R<Plan>,
    ) -> R<Arc<Plan>> {
        if key.len() > MAX_KEY {
            return build().map(Arc::new);
        }
        if let Some(c) = self.0.get() {
            let mut s = c.lock();
            if let Some(i) = s
                .plans
                .iter()
                .position(|e| e.kind == kind && e.key.as_ref() == key)
            {
                s.hits += 1;
                return Ok(s.touch(i).plan.clone());
            }
        }
        let plan = Arc::new(build()?);
        let g = &plan.graph;
        if !plan.pool.is_empty()
            || !plan.reads.is_empty()
            || plan.effects() != 0
            || g.code.len() > MAX_NODES
            || g.roots.len() > 128
            || g.roots.iter().any(|r| !matches!(r[0], 0 | 9))
        {
            return Ok(plan);
        }
        let bytes = key.len() + g.code.capacity() * 64 + g.roots.capacity() * 48 + 512;
        if bytes > MAX_BYTES {
            return Ok(plan);
        }
        let c = self.core();
        let mut s = c.lock();
        if let Some(i) = s
            .plans
            .iter()
            .position(|e| e.kind == kind && e.key.as_ref() == key)
        {
            s.hits += 1;
            return Ok(s.touch(i).plan.clone());
        }
        s.cold += 1;
        while s.plans.len() >= LIMIT || s.bytes() + bytes > MAX_BYTES {
            s.plans.pop_front();
            s.evicted += 1;
        }
        s.plans.push_back(Entry {
            kind,
            key: key.into(),
            plan: plan.clone(),
            last: Instant::now(),
            calls: 0,
            ready: None,
            bytes,
        });
        c.start(&mut s);
        Ok(plan)
    }

    pub(crate) fn touch(&self, plan: &Arc<Plan>) {
        if let Some(c) = self.0.get() {
            let mut s = c.lock();
            if let Some(i) = s.plans.iter().position(|e| Arc::ptr_eq(plan, &e.plan)) {
                s.touch(i);
            }
        }
    }

    pub(crate) fn kernel<'a>(&self, plan: &'a Arc<Plan>) -> R<crate::Kernel<'a>> {
        if let Some(c) = self.0.get() {
            let mut s = c.lock();
            if let Some(i) = s.plans.iter().position(|e| Arc::ptr_eq(plan, &e.plan)) {
                let entry = s.touch(i);
                if let Some(ready) = entry.ready.clone() {
                    s.used += 1;
                    drop(s);
                    return Ok(ready.bind(plan));
                }
                if entry.calls < 2 {
                    entry.calls += 1;
                    if entry.calls == 2 {
                        c.wake.notify_one();
                    }
                }
            }
        }
        plan.kernel()
    }

    pub(crate) fn certified(&self, instance: &str) -> bool {
        let Some(c) = self.0.get() else { return false };
        let mut s = c.lock();
        let Some(i) = s.proofs.iter().position(|e| &*e.0 == instance) else {
            return false;
        };
        let (saved, _) = s.proofs.remove(i).unwrap();
        s.proofs.push_back((saved, Instant::now()));
        true
    }

    pub(crate) fn record(&self, instance: Box<str>) {
        if instance.len() > 16384 {
            return;
        }
        let c = self.core();
        let mut s = c.lock();
        if s.proofs.len() == 8 {
            s.proofs.pop_front();
        }
        s.proofs.push_back((instance, Instant::now()));
        c.start(&mut s);
    }

    pub(crate) fn mine(&self) -> Option<u32> {
        self.0.get()?.lock().held.as_ref().map(|p| p.0)
    }
    pub(crate) fn hold(&self, n: u32, file: IssueLock) -> R<()> {
        let c = self.core();
        let mut s = c.lock();
        if s.held.is_some() {
            return Err((19, 0));
        }
        c.start(&mut s);
        if !s.running {
            return Err((11, 0));
        }
        s.held = Some((n, file, Instant::now()));
        Ok(())
    }
    pub(crate) fn renew(&self, n: u32) -> bool {
        let Some(c) = self.0.get() else { return false };
        let mut s = c.lock();
        if let Some(held) = s.held.as_mut().filter(|v| v.0 == n) {
            held.2 = Instant::now();
            return true;
        }
        false
    }
    pub(crate) fn release(&self, n: u32) -> bool {
        let Some(c) = self.0.get() else { return false };
        let mut s = c.lock();
        if s.held.as_ref().map(|p| p.0) != Some(n) {
            return false;
        }
        s.held = None;
        c.wake.notify_one();
        true
    }

    pub(crate) fn stats(&self) -> [u64; 10] {
        let Some(c) = self.0.get() else {
            return [3600, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        };
        let s = c.lock();
        [
            c.ttl.as_secs(),
            s.plans.len() as u64,
            s.proofs.len() as u64,
            s.bytes() as u64,
            s.hits,
            s.cold,
            s.plans.iter().filter(|e| e.ready.is_some()).count() as u64,
            s.used,
            s.expired,
            s.evicted,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Agent, compile};
    use serde_json::json;

    fn wait(ok: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn make(d: &Daemon, n: u8) -> Arc<Plan> {
        let code = [10, 0, 128 + n, 32, 48];
        d.build(Kind::Source, &code, || compile(&code)).unwrap()
    }

    #[test]
    fn exact_idle_boundary_refresh_capacity_and_evidence() {
        let d = Daemon::default();
        let a = make(&d, 1);
        let b = make(&d, 2);
        assert!(Arc::ptr_eq(&a, &make(&d, 1)));
        assert!(!Arc::ptr_eq(&a, &b));
        d.record("ok".into());
        let c = d.core();
        let mut s = c.state.lock().unwrap();
        let t = Instant::now();
        s.plans[0].last = t;
        s.plans[1].last = t + Duration::from_secs(1);
        s.proofs[0].1 = t;
        s.prune(t + TTL - Duration::from_nanos(1), TTL);
        assert_eq!((s.plans.len(), s.proofs.len()), (2, 1));
        s.prune(t + TTL, TTL);
        assert_eq!((s.plans.len(), s.proofs.len(), s.expired), (1, 0, 2));
        assert!(Arc::ptr_eq(&a, &s.plans[0].plan));
        drop(s);
        assert!(!d.certified("ok"));
        assert_eq!(b.kernel().unwrap().apply(&[4]).unwrap(), [6]);
        for n in 0..32 {
            make(&d, n);
        }
        assert_eq!(d.stats()[1], 16);
        assert!(d.stats()[9] > 0 && d.stats()[3] <= MAX_BYTES as u64);
        assert!(!Arc::ptr_eq(&a, &make(&d, 1)));
        d.record("z".repeat(16385).into_boxed_str());
        assert_eq!(d.stats()[2], 0);
    }

    #[test]
    fn sleeping_worker_prunes_without_a_request_and_restarts() {
        let mut d = Daemon::default();
        d.core();
        Arc::get_mut(d.0.get_mut().unwrap()).unwrap().ttl = Duration::from_millis(55);
        for _ in 0..2 {
            let p = make(&d, 1);
            d.record("ok".into());
            wait(|| {
                let s = d.core().state.lock().unwrap();
                !s.running && s.plans.is_empty() && s.proofs.is_empty()
            });
            assert_eq!(p.kernel().unwrap().apply(&[33]).unwrap(), [34]);
        }
        assert_eq!(d.stats()[8], 4);
        let p = make(&d, 1);
        let weak = Arc::downgrade(d.core());
        drop(d);
        wait(|| weak.upgrade().is_none());
        assert_eq!(Arc::strong_count(&p), 1);
    }

    #[test]
    fn promoted_schedule_is_bound_to_original_and_retains_exact_faults() {
        let d = Daemon::default();
        let mut src = vec![10, 0];
        for _ in 0..60 {
            src.extend([129, 32])
        }
        src.push(48);
        for op in [32, 33, 36, 38, 43] {
            for n in (3..src.len() - 1).step_by(2) {
                src[n] = op
            }
            let p = d.build(Kind::Source, &src, || compile(&src)).unwrap();
            for _ in 0..2 {
                d.kernel(&p).unwrap();
            }
            wait(|| {
                d.core()
                    .state
                    .lock()
                    .unwrap()
                    .plans
                    .back()
                    .unwrap()
                    .ready
                    .is_some()
            });
            let mut hot = d.kernel(&p).unwrap();
            let mut cold = p.kernel().unwrap();
            for x in [1, 0, 41, u64::MAX, 999, 0] {
                assert_eq!(cold.apply(&[x]), hot.apply(&[x]));
            }
            let input: Vec<_> = (0..512).map(|x| x + 128).collect();
            let mut a = [0; 512];
            let mut b = [0; 512];
            assert_eq!(cold.batch(&input, &mut a), hot.batch(&input, &mut b));
            assert_eq!(a, b);
        }
        assert_eq!(d.stats()[7], 5);
    }

    #[test]
    fn build_domains_and_edit_isolation() {
        let mut a = Agent::open(None).unwrap();
        let src = json!([10, 0, 129, 32, 48]);
        let load = json!([0, src]);
        let e = a.request(&load).unwrap()[1].clone();
        let x = a.request(&json!([1, e, [], [6]])).unwrap();
        assert_eq!(x[2][0][1], 7);
        a.request(&json!([6, x[1], 1, 3, 100])).unwrap();
        let e = a.request(&load).unwrap()[1].clone();
        assert_eq!(a.request(&json!([1, e, [], [6]])).unwrap()[2][0][1], 7);
        assert_eq!(a.build_stats()[4], 1);
        assert!(a.load_program(&[10, 0, 129, 32, 48]).is_err());
        let q = json!({"call":"compile","args":[["arg",0],["const",1],["add",0,1]]});
        assert_eq!(a.tool(&q)["ref"], 1);
        assert_eq!(a.tool(&q)["ref"], 2);
        let bin = a.program_image(1).unwrap();
        assert_eq!(a.load_program(&bin).unwrap(), 3);
        assert_eq!(a.load_program(&bin).unwrap(), 4);
        let mut invalid = bin;
        invalid[5] ^= 1;
        assert!(a.load_program(&invalid).is_err());
        assert_eq!(&a.build_stats()[4..6], &[3, 3]);
        assert_eq!(Agent::open(None).unwrap().build_stats()[1], 0);
        let p = make(&a.session.daemon, 1);
        assert!(
            a.session
                .daemon
                .build(Kind::Source, &[4], || Err((1, 0)))
                .is_err()
        );
        assert_eq!(p.effects(), 0);
    }
}
