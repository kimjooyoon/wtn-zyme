use super::*;

fn digest(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    })
}

fn checkpoint(v: &Value) -> Option<()> {
    let [lineage, end, root] = rows(v)? else {
        return None;
    };
    digest(lineage)?;
    number(end)?;
    digest(root)?;
    Some(())
}

fn roots(log: &Log, history: &Value) -> Option<Vec<Value>> {
    let lineage = digest(history)?;
    let mut root = hash(&json!(["zyme.crash.root", 1, lineage]));
    let mut chain = vec![json!([lineage, 0, root])];
    for group in &log.groups {
        root = hash(&json!([root, group.key, group.end, group.members]));
        chain.push(json!([lineage, group.end, root]));
    }
    Some(chain)
}

fn select(chain: &[Value], candidates: &Value) -> Option<Value> {
    let mut best = 0;
    for row in rows(candidates)? {
        let [candidate, selected] = rows(row)? else {
            return None;
        };
        checkpoint(candidate)?;
        if selected.as_bool()?
            && let Some(k) = chain.iter().position(|v| v == candidate)
        {
            best = best.max(k);
        }
    }
    chain.get(best).cloned()
}

struct Replay<'a> {
    log: &'a Log,
    anchor: &'a Value,
    start: usize,
}

impl Replay<'_> {
    fn seal(&self, n: usize, staged: usize) -> String {
        hash(&json!([
            "zyme.crash.cursor",
            1,
            self.log.pin,
            self.anchor,
            n,
            staged
        ]))
    }

    fn cursor(&self, v: &Value) -> Option<(usize, usize)> {
        if v.is_null() {
            return Some((self.start, 0));
        }
        let [n, staged, seal] = rows(v)? else {
            return None;
        };
        let (n, staged) = (number(n)?, number(staged)?);
        if n < self.start
            || staged >= self.log.groups.get(n)?.members.len()
            || (n == self.start && staged == 0)
            || digest(seal)? != self.seal(n, staged)
        {
            return None;
        }
        Some((n, staged))
    }

    fn view(&self, n: usize, staged: usize) -> Value {
        let hex = self.log.image(n).0;
        let seal = self.seal(n, staged);
        if n == self.log.groups.len() {
            json!(["done", hex, null, seal])
        } else {
            json!(["more", hex, [n, staged, seal], seal])
        }
    }

    fn rebuild(&self, cursor: &Value, budget: &Value) -> Option<Value> {
        let (mut n, mut staged) = self.cursor(cursor)?;
        let mut left = number(budget).filter(|b| (1..=LIMIT).contains(b))?;
        while n < self.log.groups.len() && left > 0 {
            let members = self.log.groups[n].members.len();
            let take = left.min(members - staged);
            staged += take;
            left -= take;
            if staged == members {
                n += 1;
                staged = 0;
            }
        }
        Some(self.view(n, staged))
    }

    fn reopen(
        &self,
        rebuild: &Value,
        serial: &Value,
        first: &Value,
        second: &Value,
    ) -> Option<Value> {
        let [status, image, cursor, seal] = rows(rebuild)? else {
            return None;
        };
        bytes(image)?;
        digest(seal)?;
        bytes(serial)?;
        bytes(first)?;
        bytes(second)?;
        match status.as_str()? {
            "more" if !cursor.is_null() => {
                let (n, staged) = self.cursor(cursor)?;
                if *rebuild != self.view(n, staged) {
                    return Some(json!(["quarantine", "rebuild"]));
                }
                return Some(json!(["hold", "incomplete"]));
            }
            "done" if cursor.is_null() => {}
            _ => return None,
        }
        let out = if *rebuild != self.view(self.log.groups.len(), 0) {
            json!(["quarantine", "rebuild"])
        } else if image != serial {
            json!(["quarantine", "serial"])
        } else if first != serial {
            json!(["quarantine", "first"])
        } else if second != serial {
            json!(["quarantine", "second"])
        } else if !self.log.pending.is_empty() {
            json!(["hold", "uncommitted"])
        } else {
            json!(["stable", image])
        };
        Some(out)
    }
}

pub(super) fn decide(log: &Log, name: &str, args: &[&Value]) -> Option<Value> {
    let (history, args) = args.split_first()?;
    let chain = roots(log, history)?;
    match (name, args) {
        ("crash_group", []) => {
            let (hex, offsets) = log.image(log.groups.len());
            return Some(json!([hex, offsets, log.pending, chain.last()?]));
        }
        ("crash_checkpoint", [candidates]) => return select(&chain, candidates),
        _ => {}
    }
    let (&anchor, rest) = args.split_first()?;
    checkpoint(anchor)?;
    let Some(start) = chain.iter().position(|v| v == anchor) else {
        return Some(json!(["quarantine", "checkpoint"]));
    };
    let replay = Replay { log, anchor, start };
    match (name, rest) {
        ("crash_suffix", []) => Some(json!(
            log.groups[start..]
                .iter()
                .map(|g| g.key)
                .collect::<Vec<_>>()
        )),
        ("crash_rebuild", [cursor, budget]) => replay.rebuild(cursor, budget),
        ("crash_open", [rebuild, serial, first, second]) => {
            replay.reopen(rebuild, serial, first, second)
        }
        _ => None,
    }
}
