use super::*;
use std::io;

pub struct Epochs(BTreeMap<u64, Root>);

struct Remaining(usize);

impl io::Write for Remaining {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(bytes.len())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn name(op: u16) -> Option<&'static str> {
    let step = STEPS.get(usize::from(op.checked_sub(STEPS[0].id)?))?;
    (step.id == op).then_some(step.name)
}

impl Epochs {
    pub fn steps() -> impl ExactSizeIterator<Item = (u16, &'static str)> {
        STEPS.iter().map(|step| (step.id, step.key))
    }

    pub fn open(images: &Value) -> R<Self> {
        readers::images(images)
            .filter(|bank| !bank.is_empty())
            .map(Self)
            .ok_or((27, 2))
    }

    pub fn single(op: u16, args: &[&Value]) -> R<Value> {
        run(name(op).ok_or((27, 0))?, args)
    }

    fn get(&self, rev: &Value) -> Option<&Root> {
        self.0.get(&positive(rev)?)
    }

    fn visible(&self, versions: &Value) -> Option<BTreeMap<u64, &Root>> {
        let mut roots = BTreeMap::new();
        for v in list(versions, 0, 16)? {
            let root = self.get(v)?;
            if roots.insert(root.rev, root).is_some() {
                return None;
            }
        }
        Some(roots)
    }

    fn pinned(&self, owner: Host, rev: &Value, handle: &Value) -> Option<&Root> {
        let root = self.get(rev)?;
        (root.handle(owner)? == *handle).then_some(root)
    }

    fn eval(&self, step: &Value) -> Option<Value> {
        let (code, args) = list(step, 2, 6)?.split_first()?;
        let name = name(u16::try_from(code.as_u64()?).ok()?)?;
        match (name, args) {
            ("epoch_share", [r, owners]) => readers::share(self.get(r)?, owners),
            ("epoch_ack", [owner, ack, available]) => {
                readers::after_ack(host(owner)?, ack, &self.visible(available)?)
            }
            ("epoch_handoff", [available, from, to]) => {
                readers::handoff(&self.visible(available)?, from, to)
            }
            ("epoch_recover", [r, owner, saved, cursor]) => {
                readers::recover(self.get(r)?, host(owner)?, saved, cursor)
            }
            ("epoch_delta", [owner, a, b, keys]) => {
                let owner = host(owner)?;
                let load = |v: &Value| {
                    let (rev, h) = pair(v)?;
                    self.pinned(owner, rev, h)
                };
                scan::changes(load(a)?, load(b)?, keys)
            }
            (_, [r, owner, h, args @ ..]) => {
                let root = self.pinned(host(owner)?, r, h)?;
                match args {
                    [a] => root.read(name, h, &[a]),
                    [a, b] => root.read(name, h, &[a, b]),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn run(&self, steps: &Value, cap: &Value) -> R<Value> {
        let steps = list(steps, 1, MAX).ok_or((27, 3))?;
        let cap = cap.as_u64().filter(|n| *n <= 65536).ok_or((27, 4))?;
        let mut left = Remaining(
            (cap as usize)
                .checked_sub(b"[64,105,[],false]".len())
                .ok_or((4, 0))?,
        );
        let mut rows = Vec::with_capacity(steps.len());
        for (i, step) in steps.iter().enumerate() {
            let output = self.eval(step).ok_or((27, i))?;
            left.0 = left.0.checked_sub(usize::from(i != 0)).ok_or((4, i))?;
            serde_json::to_writer(&mut left, &output).map_err(|_| (4, i))?;
            rows.push(output)
        }
        Ok(Value::Array(vec![
            64.into(),
            105.into(),
            Value::Array(rows),
            false.into(),
        ]))
    }
}
