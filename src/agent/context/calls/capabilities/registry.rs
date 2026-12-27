impl Graph {
    pub(super) fn add(
        &mut self,
        id: Id,
        key: &'static str,
        kind: Kind,
        tags: &'static str,
    ) -> R<()> {
        if id == 0 || key.is_empty() || self.nodes.contains_key(&id) || self.names.contains_key(key)
        {
            return Err((27, id as usize));
        }
        self.names.insert(key, id);
        self.nodes.insert(
            id,
            Node {
                key,
                tags,
                kind,
                out: vec![],
                back: vec![],
            },
        );
        Ok(())
    }

    fn id(&self, key: &str) -> R<Id> {
        self.names.get(key).copied().ok_or((36, 0))
    }

    pub(super) fn tags(&mut self, key: &str, tags: &'static str) -> R<()> {
        let id = self.id(key)?;
        self.nodes.get_mut(&id).unwrap().tags = tags;
        Ok(())
    }

    pub(super) fn link(&mut self, src: &str, rel: Relation, dst: &str) -> R<()> {
        let (a, b) = (self.id(src)?, self.id(dst)?);
        if a == b || self.nodes[&a].out.contains(&(rel, b)) {
            return Err((27, a as usize));
        }
        self.nodes.get_mut(&a).unwrap().out.push((rel, b));
        self.nodes.get_mut(&b).unwrap().back.push((rel, a));
        Ok(())
    }

    fn build() -> R<Self> {
        let mut g = Self::default();
        for (base, names, kind) in [
            (100, FLOW.as_slice(), Call),
            (150, JOBS.as_slice(), Call),
            (170, HOST.as_slice(), Managed),
            (300, EVENTS.as_slice(), Event),
        ] {
            for (i, &key) in names.iter().enumerate() {
                g.add(base + i as Id, key, kind, "")?;
            }
        }
        let types = ["root", "u64", "utf8", "bytes", "bool"];
        for (i, key) in types.into_iter().enumerate() {
            g.add(
                400 + i as Id,
                key,
                Type,
                [
                    "sink",
                    "integer amount",
                    "symbol account",
                    "code",
                    "bit boolean",
                ][i],
            )?;
        }
        policy::attach(&mut g)?;
        super::impact::attach(&mut g)?;
        for key in FLOW.iter().chain(&JOBS).chain(&HOST) {
            g.link("zyme", Offers, key)?;
            if super::needs_program(key) {
                g.link(
                    key,
                    Requires,
                    if *key == "improve" {
                        "training_data"
                    } else {
                        "retained_program"
                    },
                )?;
            }
        }
        for key in JOBS {
            g.link("catalog", Offers, key)?
        }
        for key in EVENTS {
            g.link("events", Offers, key)?
        }
        for (key, rel) in g
            .nodes
            .values()
            .filter_map(|n| match n.kind {
                Excluded => Some((n.key, Excludes)),
                External => Some((n.key, Delegates)),
                _ => None,
            })
            .collect::<Vec<_>>()
        {
            g.link("zyme", rel, key)?
        }
        for op in 0..=u8::MAX {
            let Some((input, out)) = ports(op) else {
                continue;
            };
            let key = match op {
                1 => "const",
                2 => "symbol",
                3 => "code",
                10 => "arg",
                16 => "read_balance",
                17 => "read_offers",
                18 => "phase_totals",
                32..=46 => OPS[usize::from(op - 32)],
                48 => "emit",
                49 => "branch",
                50 => "emit_compile",
                51 => "literal_prefix",
                52 => "tune",
                53 => "emit_program",
                54 => "emit_bool",
                64 => "intent_deposit",
                65 => "intent_offer",
                66 => "intent_goal",
                _ => return Err((27, op as usize)),
            };
            g.add(200 + Id::from(op), key, Op, "")?;
            g.link(
                if matches!(op, 32..=46) {
                    "operators"
                } else {
                    "link"
                },
                Offers,
                key,
            )?;
            let mut seen = 0u8;
            for ty in input {
                if seen & (1 << ty) == 0 {
                    g.link(key, Input, types[ty as usize])?;
                    seen |= 1 << ty;
                }
            }
            g.link(key, Output, types[out as usize])?;
            if matches!(op, 16..=18 | 64..=66) {
                g.link(key, Requires, "host_authority")?
            }
        }
        g.seal()?;
        Ok(g)
    }

    fn seal(&self) -> R<()> {
        let root = self.id("zyme")?;
        let mut visited = BTreeSet::from([root]);
        let mut todo = vec![root];
        while let Some(id) = todo.pop() {
            let n = &self.nodes[&id];
            if !n.key.bytes().all(|b| b.is_ascii_graphic())
                || !n.tags.bytes().all(|b| b.is_ascii_graphic() || b == 32)
            {
                return Err((27, id.into()));
            }
            let has = |r| n.out.iter().any(|&(rel, _)| rel == r);
            let parent = |r| n.back.contains(&(r, root));
            let checked = n.out.iter().any(|&(rel, to)| {
                rel == Because
                    && self
                        .nodes
                        .get(&to)
                        .is_some_and(|node| node.out.iter().any(|&(edge, _)| edge == CheckedBy))
            });
            if !match n.kind {
                Excluded => parent(Excludes) && checked && has(Alternative),
                External => parent(Delegates) && checked,
                Goal => parent(Targets) && has(Because) && has(Requires),
                Check => n.back.iter().any(|&(rel, _)| rel == CheckedBy),
                Tool => has(CheckedBy) && n.back.iter().any(|&(rel, _)| rel == Offers),
                Contract | Metric => {
                    has(CheckedBy) && n.back.iter().any(|&(rel, _)| rel == MeasuredBy)
                }
                Op => has(Output),
                _ => true,
            } {
                return Err((27, id.into()));
            }
            for &(rel, to) in &n.out {
                let dst = self.nodes.get(&to).ok_or((36, to.into()))?;
                if !dst.back.contains(&(rel, id))
                    || !match rel {
                        CheckedBy => dst.kind == Check,
                        ConsumedBy => dst.kind == Consumer,
                        ComparedAt => n.kind == Contract && dst.kind == Consumer,
                        MeasuredBy => {
                            matches!(dst.kind, Contract | Metric)
                                && matches!(
                                    n.kind,
                                    Call | Wire(_)
                                        | Bridge(_, _)
                                        | Op
                                        | Event
                                        | Managed
                                        | Certified
                                )
                        }
                        Input | Output => n.kind == Op && dst.kind == Type,
                        Excludes => dst.kind == Excluded,
                        Delegates => dst.kind == External,
                        Targets => dst.kind == Goal,
                        Prioritizes | Because => matches!(dst.kind, Rule | Identity),
                        Offers | Uses | Requires | Prefers | Fallback => {
                            !matches!(dst.kind, Excluded | Goal | External | Check)
                        }
                        Alternative => !matches!(dst.kind, Excluded | Goal | Check),
                    }
                {
                    return Err((27, id.into()));
                }
                if visited.insert(to) {
                    todo.push(to)
                }
            }
        }
        if let Some(&id) = self.nodes.keys().find(|id| !visited.contains(id)) {
            return Err((36, id.into()));
        }
        Ok(())
    }

    fn get() -> R<&'static Self> {
        static GRAPH: OnceLock<R<Graph>> = OnceLock::new();
        GRAPH.get_or_init(Self::build).as_ref().map_err(|e| *e)
    }
}
