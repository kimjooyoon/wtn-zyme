struct Pages<'a> {
    file: &'a File,
    ends: Vec<(Name, Name)>,
    ready: VecDeque<Loaded>,
    raw: Vec<u8>,
}

impl Pages<'_> {
    fn read(&mut self, key: &str, page: usize, b: &Block) -> Option<&mut Loaded> {
        if let Some(i) = self.ready.iter().position(|p| p.offset == b.offset) {
            self.ready.swap(0, i);
        } else {
            if self.ready.len() == 2 {
                self.ready.pop_back();
            }
            self.ready.push_front(Loaded {
                key: key.into(),
                page,
                offset: b.offset,
                entries: b.load(self.file, &mut self.raw).ok()?,
                last: 0,
            });
        }
        self.ready.front_mut()
    }

    fn find(&mut self, state: &State, id: &str, who: &str) -> Option<Hit> {
        if let Some(index) = &state.index {
            let (key, slot, owner, earned) = index.find(id, who)?;
            return Some(Hit {
                key,
                page: slot / crate::PAGE,
                mask: 1u64 << (slot % crate::PAGE),
                owner,
                earned,
            });
        }
        if let Some(i) = self.ready.iter().position(|p| p.contains(id)) {
            self.ready.swap(0, i);
            return self.ready.front_mut()?.lookup(id, who);
        }
        let n = self.ends.partition_point(|(end, _)| end.as_str() < id);
        let key = self.ends.get(n)?.1.clone();
        let blocks = &state.groups.get(&key)?.blocks;
        let page = blocks.partition_point(|b| b.last.as_str() < id);
        self.read(&key, page, blocks.get(page)?)?.lookup(id, who)
    }

    fn independent(&mut self, key: &str, g: &Group, who: &str) -> Option<bool> {
        for (page, b) in g.blocks.iter().enumerate() {
            if self
                .read(key, page, b)?
                .entries
                .iter()
                .enumerate()
                .any(|(i, e)| e.payer == who && b.cancelled & (1u64 << i) == 0)
            {
                return Some(false);
            }
        }
        Some(true)
    }
}

fn credit(book: &mut Kernel<'_>, earned: u64) -> Option<u64> {
    let &[1, _, _, value] = book.apply(&[0, earned, earned, earned]).ok()? else {
        return None;
    };
    Some(value)
}

struct Decisions<'a, 'k> {
    kernel: &'a mut Kernel<'k>,
    last: Option<([u64; 11], [u64; 6])>,
}

impl Decisions<'_, '_> {
    fn apply(&mut self, args: [u64; 11]) -> Option<[u64; 6]> {
        if let Some((prior, value)) = &self.last
            && args == *prior
        {
            return Some(*value);
        }
        let value = self.kernel.apply(&args).ok()?.try_into().ok()?;
        self.last = Some((args, value));
        Some(value)
    }
}

impl Group {
    fn decide(
        &self,
        rights: &mut Decisions<'_, '_>,
        day: u64,
        flags: [bool; 5],
    ) -> Option<[u64; 6]> {
        let [maker, independent, active, payer, evidence] = flags.map(u64::from);
        rights.apply([
            day,
            self.fund.closes,
            self.fund.due,
            u64::from(self.fund.right.is_some()),
            self.counted,
            self.fund.target,
            maker,
            independent,
            active,
            payer,
            evidence,
        ])
    }
    fn cancel(&mut self, book: &mut Kernel<'_>, hit: &Hit) -> Option<()> {
        let net = credit(book, hit.earned)?;
        let block = &mut self.blocks[hit.page];
        if block.mixed & hit.mask != 0 {
            self.mixed_counted = self.mixed_counted.checked_sub(net)?;
        }
        block.cancelled |= hit.mask;
        self.orders = self.orders.checked_sub(1)?;
        self.counted = self.counted.checked_sub(net)?;
        Some(())
    }
    fn expire(&mut self) -> Option<()> {
        if self.mixed_counted == 0 {
            return Some(());
        }
        if self.fund.right.is_some() {
            for b in &mut self.blocks {
                b.reduced |= b.mixed & !(b.cancelled | b.paid);
            }
        } else {
            self.counted = self.counted.checked_sub(self.mixed_counted)?;
            for b in &mut self.blocks {
                let removed = b.mixed & !b.cancelled;
                b.cancelled |= removed;
                self.orders = self.orders.checked_sub(u64::from(removed.count_ones()))?;
            }
        }
        self.mixed_counted = 0;
        Some(())
    }
}

fn check(hex: &str, proof: &str) -> Option<bool> {
    if hex.is_empty()
        || hex.len() > 8192
        || !hex.len().is_multiple_of(2)
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let raw = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(deals::hash(&raw) == proof.strip_prefix("sha256-")?)
}
