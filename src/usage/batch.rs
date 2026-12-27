use super::*;

type Edges = BTreeSet<(usize, usize)>;

fn slots(v: &Value) -> Option<Vec<Binding>> {
    let list = rows(v)?;
    if list.is_empty() {
        return None;
    }
    let mut orders = BTreeMap::new();
    let mut result = Vec::with_capacity(list.len());
    for slot in list {
        let b = Binding::read(slot)?;
        let source = (b.octets, b.revision);
        if orders
            .insert(b.order, source)
            .is_some_and(|old| old != source)
        {
            return None;
        }
        result.push(b);
    }
    Some(result)
}

fn edges(v: &Value, len: usize) -> Option<Edges> {
    let mut edges = Edges::new();
    for edge in rows(v)? {
        let [input, dependent] = row(edge)?;
        let (i, j) = (number(input)? as usize, number(dependent)? as usize);
        if i >= len || j >= len || !edges.insert((i, j)) {
            return None;
        }
    }
    Some(edges)
}

fn propagate(edges: &Edges, affected: &mut [bool]) -> Option<()> {
    let n = affected.len();
    let mut parents = vec![0; n];
    let mut children = vec![vec![]; n];
    for &(from, to) in edges {
        parents[to] += 1;
        children[from].push(to);
    }
    let mut ready: Vec<_> = (0..n).filter(|&i| parents[i] == 0).collect();
    let mut visited = 0;
    while let Some(i) = ready.pop() {
        visited += 1;
        for &j in &children[i] {
            affected[j] |= affected[i];
            parents[j] -= 1;
            if parents[j] == 0 {
                ready.push(j);
            }
        }
    }
    (visited == n).then_some(())
}

pub(super) struct Batch {
    slots: Vec<Binding>,
    events: Events,
    confirmed: Vec<Option<u64>>,
    edges: Edges,
    affected: Vec<usize>,
    reused: Vec<usize>,
}

impl Batch {
    pub(super) fn check(
        current: &Value,
        observed: &Value,
        saved: &Value,
        links: &Value,
    ) -> Option<Self> {
        let slots = slots(current)?;
        let n = slots.len();
        let mut batch = Self {
            slots,
            events: Events::new(),
            confirmed: vec![None; n],
            edges: edges(links, n)?,
            affected: vec![],
            reused: vec![],
        };
        let mut changed = vec![false; n];
        if !saved.is_null() {
            batch.restore(saved, &mut changed)?;
        }
        propagate(&batch.edges, &mut changed)?;

        let mut fresh = BTreeMap::new();
        for (key, b) in events(observed)? {
            if !batch.events.contains_key(&key) {
                fresh.entry(b).or_insert(key);
            }
            merge(&mut batch.events, key, b)?;
        }
        for (i, dirty) in changed.into_iter().enumerate() {
            if dirty {
                batch.affected.push(i);
                batch.confirmed[i] = None;
            }
            if batch.confirmed[i].is_some() {
                batch.reused.push(i);
            } else {
                batch.confirmed[i] = fresh.get(&batch.slots[i]).copied();
            }
        }
        Some(batch)
    }

    fn restore(&mut self, saved: &Value, changed: &mut [bool]) -> Option<()> {
        let [prior, history, witnesses, links] = row(saved)?;
        let prior = slots(prior)?;
        let witnesses = rows(witnesses)?;
        let n = self.slots.len();
        if prior.len() != n || witnesses.len() != n {
            return None;
        }
        let old = edges(links, n)?;
        propagate(&old, changed)?;
        self.events = events(history)?;
        for (i, item) in witnesses.iter().enumerate() {
            changed[i] = prior[i] != self.slots[i];
            if !item.is_null() {
                let key = id(item)?;
                if self.events.get(&key)? != &prior[i] {
                    return None;
                }
                self.confirmed[i] = Some(key);
            }
        }
        for &(_, dependent) in old.symmetric_difference(&self.edges) {
            changed[dependent] = true;
        }
        Some(())
    }

    pub(super) fn view(&self, name: &str) -> Option<Value> {
        let pending = |&i: &usize| self.confirmed[i].is_none();
        let missing = || (0..self.slots.len()).filter(pending);
        Some(match name {
            "use_invalidate" => {
                let needed: Vec<_> = self.affected.iter().copied().filter(pending).collect();
                json!({"affected":self.affected,"needs_use":needed,"reused":self.reused})
            }
            "use_missing" => {
                let mut asked = BTreeSet::new();
                let queries: Vec<_> = missing()
                    .map(|i| self.slots[i])
                    .filter(|&b| asked.insert(b))
                    .map(Binding::wire)
                    .collect();
                json!(queries)
            }
            "use_route" => {
                let mut workers = BTreeMap::<u64, (Vec<usize>, Vec<usize>)>::new();
                for (i, b) in self.slots.iter().enumerate() {
                    let (done, todo) = workers.entry(b.consumer).or_default();
                    if pending(&i) {
                        todo.push(i);
                    } else {
                        done.push(i);
                    }
                }
                json!(
                    workers
                        .into_iter()
                        .map(|(w, (done, todo))| (w, done, todo))
                        .collect::<Vec<_>>()
                )
            }
            "use_resume" => {
                let open: Vec<_> = missing().collect();
                let paid: Vec<_> = self.slots.iter().map(|b| b.wire()).collect();
                json!({"cursor":open.first(),"pending":open,
                    "checkpoint":[paid,records(&self.events),self.confirmed,self.edges]})
            }
            _ => return None,
        })
    }

    pub(super) fn summary(&self, scope: Scope, export: &Value) -> Option<Value> {
        let orders: BTreeSet<_> = self.slots.iter().map(|b| b.order).collect();
        let mut allowed = BTreeSet::new();
        for item in rows(export)? {
            let order = id(item)?;
            if !orders.contains(&order) || !allowed.insert(order) {
                return None;
            }
        }
        let mut confirmed = BTreeSet::new();
        let mut visible = BTreeSet::new();
        for (b, witness) in self.slots.iter().zip(&self.confirmed) {
            if witness.is_some() && scope.actor != 0 && allowed.contains(&b.order) {
                confirmed.insert(*b);
                if scope.read.contains(&b.order) {
                    visible.insert(b.order);
                }
            }
        }
        let own = confirmed
            .iter()
            .filter(|b| b.consumer == scope.actor)
            .count();
        Some(
            json!({"to":scope.actor,"confirmed":confirmed.len(),"own":own,"visible":visible,"added":[]}),
        )
    }
}
