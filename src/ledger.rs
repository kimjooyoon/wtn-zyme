use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
use wtn_zyme::{Fault, compile, improve};
type R<T> = Result<T, Fault>;

#[derive(Clone, Copy)]
enum Grant<'a> {
    Deposit,
    Offer(&'a str),
}
struct Host<'a> {
    bin: &'a str,
    dir: PathBuf,
    who: &'a str,
    scope: Grant<'a>,
    limit: u64,
    step: u64,
}
impl Host<'_> {
    fn authorize(&self, plan: &wtn_zyme::Plan, round: usize) -> R<()> {
        let grant = match self.scope {
            Grant::Deposit => 4,
            Grant::Offer(_) => 8,
        };
        if plan.effects() & (4 | 8) & !grant != 0 {
            return Err((18, round));
        }
        Ok(())
    }
    fn read(&self, queries: &[String]) -> R<Vec<Value>> {
        if queries.is_empty() {
            return Ok(vec![]);
        }
        let mut lines = queries.join("\n");
        lines.push('\n');
        if lines.len() > 4096 {
            return Err((4, 0));
        }
        let mut child = Command::new(self.bin)
            .arg(&self.dir)
            .args(["snapshot", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| (11, 0))?;
        let sent = child.stdin.take().unwrap().write_all(lines.as_bytes());
        let out = child.wait_with_output().map_err(|_| (11, 0))?;
        if !out.status.success() || sent.is_err() || out.stdout.len() >= 1 << 24 {
            return Err((10, 0));
        }
        let values: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
            .into_iter()
            .collect::<Result<_, _>>()
            .map_err(|_| (10, 0))?;
        if values.len() != queries.len() {
            return Err((9, values.len()));
        }
        Ok(values)
    }
    fn balance(&self) -> R<u64> {
        if !self
            .dir
            .join("market.deals")
            .try_exists()
            .map_err(|_| (11, 0))?
        {
            return Ok(0);
        }
        let v = self.read(&[format!("balance {}", self.who)])?;
        if v[0]["who"] != self.who || v[0].get("error").is_some() {
            return Err((10, 0));
        }
        v[0]["has"].as_u64().ok_or((10, 0))
    }
    fn commit(&mut self, action: &Value, before: u64, log: &mut File, round: usize) -> R<u64> {
        let amount = action[3].as_u64().ok_or((18, round))?;
        if action[0] != 3
            || action[2] != self.who
            || amount == 0
            || amount > self.limit
            || amount > self.step
        {
            return Err((18, round));
        }
        let (line, expected) = if action[1] == 64 && matches!(self.scope, Grant::Deposit) {
            (
                format!("deposit {} {amount}", self.who),
                before.checked_add(amount),
            )
        } else if action[1] == 65
            && let Grant::Offer(id) = self.scope
            && action[4] == id
        {
            (
                format!("offer {id} {} {amount}", self.who),
                before.checked_sub(amount),
            )
        } else {
            return Err((18, round));
        };
        let expected = expected.ok_or((7, round))?;
        if self.balance()? != before {
            return Err((20, round));
        }
        record(log, json!([0, round, action, before]))?;
        let out = Command::new(self.bin)
            .arg(&self.dir)
            .args(["add", &line])
            .stdin(Stdio::null())
            .output()
            .map_err(|_| (21, round))?;
        let reply: Value = serde_json::from_slice(&out.stdout).map_err(|_| (21, round))?;
        record(log, json!([1, round, reply]))?;
        if !out.status.success() || reply != json!({"added":1}) {
            return Err((21, round));
        }
        self.limit -= amount;
        let after = self.balance()?;
        record(log, json!([2, round, after]))?;
        if after != expected {
            return Err((20, round));
        }
        Ok(after)
    }
}
fn record(log: &mut File, v: Value) -> R<()> {
    writeln!(log, "{v}")
        .and_then(|_| log.sync_all())
        .map_err(|_| (11, 0))?;
    writeln!(std::io::stdout().lock(), "{v}").map_err(|_| (11, 0))
}
fn number(s: &str) -> R<u64> {
    s.parse::<u64>().ok().filter(|n| *n > 0).ok_or((12, 0))
}
pub fn run(args: &[String], mut src: Vec<u8>) -> R<()> {
    let [bin, dir, who, kind, rest @ ..] = args else {
        return Err((12, 0));
    };
    let (scope, tail) = match (kind.as_str(), rest) {
        ("64", tail) => (Grant::Deposit, tail),
        ("65", [claim, tail @ ..]) if !claim.is_empty() => (Grant::Offer(claim), tail),
        _ => return Err((12, 0)),
    };
    let [total, step, rounds, id] = tail else {
        return Err((12, 0));
    };
    let rounds = number(rounds)?;
    if rounds > 64
        || id.is_empty()
        || id.len() > 96
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || who.is_empty()
        || who.len() > 255
        || who
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "#\"'\\".contains(c))
    {
        return Err((12, 0));
    }
    let mut host = Host {
        bin,
        dir: fs::canonicalize(dir).map_err(|_| (11, 0))?,
        who,
        scope,
        limit: number(total)?,
        step: number(step)?,
    };
    let mut plan = compile(&src)?;
    if plan.arity() != 0 {
        return Err((25, 0));
    }
    let state = host.dir.join(".zyme");
    fs::create_dir_all(&state).map_err(|_| (11, 0))?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state.join("lock"))
        .map_err(|_| (11, 0))?;
    lock.try_lock().map_err(|_| (19, 0))?;
    let mut log = File::create_new(state.join(format!("{id}.jsonl"))).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            (19, 0)
        } else {
            (11, 0)
        }
    })?;
    File::open(&state)
        .and_then(|f| f.sync_all())
        .map_err(|_| (11, 0))?;
    let mut goal = None;
    let mut observed = None;
    for round in 0..rounds as usize {
        host.authorize(&plan, round)?;
        let before = host.balance()?;
        if observed.is_some_and(|last| last != before) {
            return Err((20, round));
        }
        observed = Some(before);
        let (intent, policy) = if let Some((target, ref q)) = goal {
            (target, q)
        } else {
            let out = plan.eval(&host.read(plan.reads())?)?;
            let [v] = out.as_slice() else {
                return Err((18, round));
            };
            if v[0] == 4 {
                let cap = v[1].as_u64().ok_or((18, round))?;
                if cap > host.limit {
                    return Err((18, round));
                }
                host.limit = cap;
                host.step = host.step.min(cap);
                src = serde_json::from_value(v[2].clone()).map_err(|_| (13, round))?;
                plan = compile(&src)?;
                record(&mut log, json!([6, round, cap, src]))?;
                continue;
            }
            if v[0] == 1 {
                src = serde_json::from_value(v[1].clone()).map_err(|_| (13, round))?;
                plan = compile(&src)?;
                record(&mut log, json!([3, round, src]))?;
                continue;
            }
            if v[0] == 0 {
                return record(&mut log, json!([5, round, v]));
            }
            if v[0] != 3 || v[2] != who.as_str() {
                return Err((18, round));
            }
            if v[1] != 66 {
                let after = host.commit(v, before, &mut log, round)?;
                return record(&mut log, json!([5, round, after]));
            }
            if !matches!(scope, Grant::Deposit) {
                return Err((18, round));
            }
            let target = v[3].as_u64().ok_or((18, round))?;
            let q: Vec<u8> = serde_json::from_value(v[4].clone()).map_err(|_| (16, round))?;
            goal = Some((target, q));
            (target, &goal.as_ref().unwrap().1)
        };
        if before >= intent {
            return record(&mut log, json!([5, round, before]));
        }
        let gap = intent - before;
        if gap > host.limit {
            return Err((18, round));
        }
        let ceiling = next_ceiling(gap, host.step, rounds as usize - round, policy)?;
        let (mut body, amount, trials) = improve(ceiling, policy)?;
        if amount == 0 {
            return Err((17, round));
        }
        body.pop();
        let mut child = vec![2, who.len() as u8];
        child.extend(who.as_bytes());
        child.extend(body);
        child.push(64);
        let generated = compile(&child)?;
        host.authorize(&generated, round)?;
        let checked = generated.eval(&[])?;
        if checked != [json!([3, 64, who, amount])] {
            return Err((18, round));
        }
        record(&mut log, json!([4, round, gap, trials, child]))?;
        let after = host.commit(&checked[0], before, &mut log, round)?;
        observed = Some(after);
        if after == intent {
            return record(&mut log, json!([5, round, after]));
        }
    }
    Err((22, rounds as usize))
}

fn next_ceiling(gap: u64, step: u64, rounds: usize, policy: &[u8]) -> R<u64> {
    let (mut stride, mut base) = (1u128, 0u128);
    for &[lit, op] in policy.as_chunks::<2>().0 {
        let n = (lit - 128) as u128;
        if op == 32 {
            base += n
        } else {
            stride = stride.saturating_mul(n);
            base *= n;
        }
        if base > step as u128 {
            return Err((17, 0));
        }
    }
    let first = if base == 0 { stride } else { base };
    let step = step as u128;
    if first > step {
        return Err((17, 0));
    }
    let max = first + (step - first) / stride * stride;
    let gap = gap as u128;
    for k in 1..=rounds as u128 {
        if gap >= k * first && gap <= k * max && (gap - k * first).is_multiple_of(stride) {
            return Ok(step.min(gap - (k - 1) * first) as u64);
        }
    }
    Err((17, rounds))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_matches_exhaustive_reachability() {
        for a in 1..=5u8 {
            for b in 0..=5u8 {
                for step in 1..=10u64 {
                    let q = [128 + a, 34, 128 + b, 32];
                    let amounts: Vec<_> = (1..=step)
                        .filter(|&n| n >= b as u64 && (n - b as u64).is_multiple_of(a as u64))
                        .collect();
                    let mut reachable = vec![0];
                    for rounds in 1..=3 {
                        let mut next = reachable.clone();
                        for x in &reachable {
                            for y in &amounts {
                                next.push(x + y)
                            }
                        }
                        for gap in 1..=30 {
                            let result = next_ceiling(gap, step, rounds, &q);
                            assert_eq!(result.is_ok(), next.contains(&gap));
                            if let Ok(ceiling) = result {
                                let n = improve(ceiling, &q).unwrap().1;
                                assert!(amounts.contains(&n) && reachable.contains(&(gap - n)));
                            }
                        }
                        reachable = next;
                    }
                }
            }
        }
    }
}
