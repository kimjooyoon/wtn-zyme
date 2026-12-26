type R<T> = Result<T, Fault>;

struct Frame<'a> {
    version: u8,
    versions: [String; 2],
    n: usize,
    data: &'a [u8],
}

struct Query<'a> {
    versions: [String; 2],
    ids: Vec<(u64, u8, &'a str)>,
}

fn take<'a>(data: &mut &'a [u8], size: usize) -> R<&'a [u8]> {
    let (part, rest) = data.split_at_checked(size).ok_or((27, 0))?;
    *data = rest;
    Ok(part)
}

fn length(data: &mut &[u8]) -> R<usize> {
    let bytes = take(data, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
}

fn envelope(bytes: &[u8]) -> R<Frame<'_>> {
    if bytes.len() > FRAME {
        return Err((4, 0));
    }
    let (head, mut data) = bytes.split_first_chunk::<12>().ok_or((27, 0))?;
    let spec = match head[6] {
        13 => SPEC,
        14 => inspect::SPEC,
        15 => earn::SPEC,
        16 => earn::cost::SPEC,
        17 => edge::SPEC,
        18 => matching::SPEC,
        19 => reuse::SPEC,
        20 => pages::SPEC,
        21 => purchase::SPEC,
        22 => confirm::SPEC,
        23 => confirm::span::SPEC,
        24 => confirm::follow::SPEC,
        25 => confirm::follow::sequence::SPEC,
        26 => confirm::approved::SPEC,
        _ => return Err((27, 0)),
    };
    if head[..4] != ((data.len() + 8) as u32).to_le_bytes()
        || head[4..8] != [0x93, 3, head[6], 0xc6]
        || head[8..] != (data.len() as u32).to_be_bytes()
    {
        return Err((27, 0));
    }
    if lines::to_hex(take(&mut data, 32)?) != deals::hash(spec) {
        return Err((31, 2));
    }
    let versions = [
        lines::to_hex(take(&mut data, 32)?),
        lines::to_hex(take(&mut data, 32)?),
    ];
    let n = length(&mut data)?;
    if !(1..=128).contains(&n) {
        return Err((4, 0));
    }
    Ok(Frame {
        version: head[6],
        versions,
        n,
        data,
    })
}

fn decode(frame: Frame<'_>) -> R<Query<'_>> {
    let Frame {
        version,
        versions,
        n,
        mut data,
    } = frame;
    let mut ids = Vec::with_capacity(n);
    for i in 0..n {
        let call = u64::from_le_bytes(take(&mut data, 8)?.try_into().map_err(|_| (27, i))?);
        if !(1..1 << 53).contains(&call) || ids.iter().any(|(seen, _, _)| *seen == call) {
            return Err((26, i));
        }
        let op = if version == 13 {
            0
        } else {
            take(&mut data, 1)?[0]
        };
        if op > 2 {
            return Err((26, i));
        }
        let len = length(&mut data)?;
        if !(1..=500).contains(&len) {
            return Err((26, i));
        }
        let id = str::from_utf8(take(&mut data, len)?).map_err(|_| (26, i))?;
        lines::events::name(id, 500).map_err(|_| (26, i))?;
        ids.push((call, op, id));
    }
    if !data.is_empty() {
        return Err((27, n));
    }
    Ok(Query { versions, ids })
}

struct Scope {
    needs: Store<Document>,
    deals: Store<Ledger>,
    bound: Option<bound::Binding>,
}

impl Scope {
    fn open(bound: bool) -> R<Self> {
        let err = |_| (18, 0);
        let root = env::current_dir().map_err(err)?;
        let tmp = env::temp_dir().canonicalize().map_err(err)?;
        if root.parent() != Some(&tmp)
            || !root
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"zyme-received-"))
            || root.metadata().map_err(err)?.mode() & 0o077 != 0
        {
            return Err((18, 0));
        }
        if bound {
            return bound::Binding::inherited(root);
        }
        if fs::read_dir(&root).map_err(err)?.count() != 2 {
            return Err((18, 0));
        }
        for name in ["market.needs", "market.deals"] {
            let meta = root.join(name).symlink_metadata().map_err(err)?;
            if !meta.is_file()
                || meta.mode() & 0o077 != 0
                || meta.nlink() != 1
                || meta.len() > 1 << 24
            {
                return Err((18, 0));
            }
        }
        Ok(Self {
            needs: Store::with_keys("market.needs", root.join("keys")),
            deals: Store::with_keys("market.deals", root.join("keys")),
            bound: None,
        })
    }

    fn snapshot(&mut self, versions: &[String; 2]) -> R<(&Document, &Ledger)> {
        if let Some(bound) = &self.bound {
            bound.check()?;
        }
        let (needs, a) = self.needs.read_versioned().map_err(|_| (11, 0))?;
        if versions[0] != a {
            return Err((31, 0));
        }
        let (deals, b) = self.deals.read_versioned().map_err(|_| (11, 1))?;
        if versions[1] != b {
            return Err((31, 1));
        }
        if let Some(bound) = &self.bound {
            bound.check()?;
        }
        Ok((needs, deals))
    }

    fn paired<T>(
        &mut self,
        pins: &[String; 2],
        read: impl FnOnce(&Document, &Ledger) -> R<T>,
    ) -> R<T> {
        let (needs, deals) = self.snapshot(pins)?;
        let result = read(needs, deals)?;
        self.snapshot(pins)?;
        Ok(result)
    }
}

fn policy(spec: &Value, bytes: &[u8], inputs: usize, outputs: usize) -> R<Plan> {
    if deals::hash(bytes) != spec["code"] {
        return Err((31, 2));
    }
    let plan = compile(bytes)?;
    if plan.arity() != inputs
        || !plan.reads().is_empty()
        || plan.effects() != 0
        || plan.kernel()?.width() != outputs
    {
        return Err((26, 0));
    }
    Ok(plan)
}

fn actor() -> R<(String, u8)> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let (channel, index, bound) = match args.as_slice() {
        [channel, index] => (channel, index, 0),
        [channel, index, mode] if mode == "1" => (channel, index, 1),
        [channel, index, mode] if mode == "2" => (channel, index, 2),
        [channel, index, mode] if mode == "3" => (channel, index, 3),
        _ => return Err((18, 0)),
    };
    let index = index
        .to_str()
        .and_then(|n| n.parse::<u16>().ok())
        .ok_or((18, 0))?;
    if channel != "3" || !(1..=4).contains(&index) {
        return Err((18, 0));
    }
    let host: Value = serde_json::from_slice(HOST).map_err(|_| (27, 0))?;
    host["actors"][usize::from(index)]
        .as_str()
        .map(|actor| (actor.to_owned(), bound))
        .ok_or((18, 0))
}
