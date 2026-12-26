use super::{BTreeSet, R, Value, hash, json, list, n, pin, schema};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn targets(kind: u64, values: &Value) -> R<Vec<u64>> {
    let mut result = vec![];
    let max = schema()["classes"][0][2].as_array().unwrap().len() as u64;
    for k in list(values)? {
        let x = n(k)?;
        if !(match kind {
            1 => x < max,
            2 => (18..=21).contains(&x),
            _ => false,
        }) || result.last().is_some_and(|&a| a >= x)
        {
            return Err((27, 5));
        }
        result.push(x)
    }
    if result.is_empty() {
        return Err((27, 5));
    }
    Ok(result)
}

pub(super) fn plan(tickets: &[Value]) -> R<Value> {
    if tickets.is_empty() {
        return Ok(json!([62, null]));
    }
    let mut ids = BTreeSet::new();
    let mut ready = vec![];
    for (i, t) in tickets.iter().enumerate() {
        let [id, p, kind, revision, pins, selectors] = list(t)? else {
            return Err((27, i));
        };
        let id = n(id)?;
        let p = n(p)?;
        let ordered = list(pins)?;
        if id == 0
            || !ids.insert(id)
            || p > 255
            || !pin(revision, 40)
            || !(1..=8).contains(&ordered.len())
            || ordered.iter().any(|v| !pin(v, 64))
        {
            return Err((27, i));
        }
        ready.push((255 - p, id, t, targets(n(kind)?, selectors)?));
    }
    ready.sort_unstable_by_key(|a| (a.0, a.1));
    let head = ready[0].2;
    let mut union = BTreeSet::new();
    let mut links = vec![];
    for (_, id, t, items) in &ready {
        if t[2] == head[2] && t[3] == head[3] && t[4] == head[4] {
            union.extend(items.iter().copied());
            links.push(json!([id, items]))
        }
    }
    let payload = json!([head[2], head[3], head[4], union, links]);
    Ok(json!([62, hash(&payload), payload]))
}

fn io(_: std::io::Error) -> crate::Fault {
    (11, 0)
}

fn private(root: &Path) -> R<()> {
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(root)
        .map_err(io)?;
    let m = fs::symlink_metadata(root).map_err(io)?;
    if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
        return Err((11, 0));
    }
    Ok(())
}

fn open(path: &Path) -> R<File> {
    if let Ok(m) = path.symlink_metadata()
        && !m.is_file()
    {
        return Err((11, 0));
    }
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
        .map_err(io)
}

type State = (u64, Vec<Value>, Value, Vec<Value>, Vec<Value>);

fn txn<T>(root: &Path, f: impl FnOnce(&mut State) -> R<T>) -> R<T> {
    private(root)?;
    let gate = open(&root.join("control"))?;
    gate.lock().map_err(io)?;
    let path = root.join("pending");
    let mut bytes = vec![];
    open(&path)?
        .take(2 << 20)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    let mut state: State = if bytes.is_empty() {
        (1, vec![], Value::Null, vec![], vec![])
    } else {
        serde_json::from_slice(&bytes).map_err(|_| (31, 0))?
    };
    let result = f(&mut state)?;
    let out = serde_json::to_vec(&state).unwrap();
    if bytes != out {
        if out.len() >= 2 << 20 {
            return Err((4, 0));
        }
        let tmp = root.join("next");
        let mut file = open(&tmp)?;
        file.set_len(0).map_err(io)?;
        file.write_all(&out).map_err(io)?;
        file.sync_data().map_err(io)?;
        fs::rename(tmp, path).map_err(io)?;
    }
    Ok(result)
}

fn remember(log: &mut Vec<Value>, row: Value) {
    if log.len() >= 64 {
        log.remove(0);
    }
    log.push(row)
}

fn query(dir: &Path, args: &[Value]) -> R<Vec<Value>> {
    txn(dir, |(seq, pending, active, history, notes)| match args {
        [] => Ok(vec![
            json!([pending.len(), active.get(1), history.len(), notes.len()]),
            plan(pending)?,
        ]),
        [s] if s == "list" => Ok(pending.clone()),
        [s] if s == "next" => Ok(vec![plan(pending)?]),
        [s] if s == "history" => Ok(history.iter().rev().cloned().collect()),
        [s] if s == "feedback" => Ok(notes.iter().rev().cloned().collect()),
        [s, p, k, r, pins, checks] if s == "put" => {
            if pending.len() >= 128 {
                return Err((4, 128));
            }
            let t = json!([*seq, p, k, r, pins, checks]);
            let id = *seq;
            *seq = seq.checked_add(1).ok_or((4, 0))?;
            pending.push(t);
            let batch = plan(pending)?;
            Ok(vec![json!([id, batch[1]])])
        }
        [s, id, level] if s == "priority" && n(level)? <= 255 => {
            let t = pending.iter_mut().find(|t| t[0] == *id).ok_or((36, 0))?;
            t[1] = level.clone();
            Ok(vec![plan(pending)?])
        }
        [s, id] if s == "cancel" => {
            let i = pending.iter().position(|t| t[0] == *id).ok_or((36, 0))?;
            pending.remove(i);
            Ok(vec![plan(pending)?])
        }
        [s, from, rel, to]
            if s == "feedback"
                && from != to
                && schema()["feedback"].as_array().unwrap().contains(rel) =>
        {
            let anchor = |ticket: &Value| -> R<Value> {
                let id = n(ticket)?;
                for b in std::iter::once(&*active).chain(history.iter().rev()) {
                    if id > 0
                        && b[2][4]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|r| r[0] == id))
                    {
                        return Ok(json!([id, b[1]]));
                    }
                }
                if let Some(t) = pending.iter().find(|t| t[0] == id) {
                    return Ok(json!([id, hash(t)]));
                }
                Err((36, 0))
            };
            let row = json!([anchor(from)?, rel, anchor(to)?]);
            if !notes.contains(&row) {
                remember(notes, row.clone())
            }
            Ok(vec![row])
        }
        _ => Err((27, 0)),
    })
}

fn root() -> R<PathBuf> {
    if let Some(path) = std::env::var_os("ZYME_QUEUE_ROOT") {
        let p = PathBuf::from(path);
        if !p.is_absolute() {
            return Err((11, 0));
        }
        return Ok(p);
    }
    crate::agent::queue_path().ok_or((11, 0))
}

pub fn call(args: &[Value]) -> R<Vec<Value>> {
    query(&root()?, args)
}

fn exclusive(dir: &Path) -> R<File> {
    private(dir)?;
    let f = open(&dir.join("execution"))?;
    f.try_lock().map_err(|_| (19, 0))?;
    Ok(f)
}

fn current(sha: &Value) -> bool {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|x| x.status.success())
            .map(|x| x.stdout)
    };
    git(&["rev-parse", "HEAD"]).is_some_and(|v| sha == String::from_utf8_lossy(&v).trim())
        && git(&["status", "--porcelain", "--untracked-files=normal"]).is_some_and(|v| v.is_empty())
}

fn execute(
    dir: &Path,
    expected: &str,
    run: impl FnOnce(&Value, File) -> R<(bool, Value)>,
) -> R<Value> {
    let owner = exclusive(dir)?;
    let batch = txn(dir, |(_, pending, active, log, _)| {
        if !active.is_null() {
            remember(log, json!([62, active[1], active[2], "interrupted"]));
            *active = Value::Null
        }
        let next = plan(pending)?;
        if next[1] != expected || next[2].is_null() {
            return Ok(None);
        }
        let links = list(&next[2][4])?;
        pending.retain(|t| !links.iter().any(|r| r[0] == t[0]));
        *active = next.clone();
        Ok(Some(next))
    })?
    .ok_or((31, 0))?;
    let outcome = run(&batch[2], owner.try_clone().map_err(io)?);
    let (result, evidence) = match &outcome {
        Ok((true, details)) => ("passed", details),
        Ok((false, _)) => ("failed", &Value::Null),
        Err(_) => ("invalid", &Value::Null),
    };
    let receipt = json!([62, batch[1], batch[2], result, evidence]);
    txn(dir, |(_, _, active, log, _)| {
        if active != &batch {
            return Err((31, 0));
        }
        remember(log, receipt.clone());
        *active = Value::Null;
        Ok(())
    })?;
    outcome?;
    Ok(receipt)
}

fn inspect(cmd: &mut Command, selectors: &Value) -> R<(bool, Value)> {
    let mut child = cmd.stdout(Stdio::piped()).spawn().map_err(io)?;
    let mut bytes = vec![];
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(1048577)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > 1048576 {
        let _ = child.kill();
        let _ = child.wait();
        return Err((4, 0));
    }
    if !child.wait().map_err(io)?.success() {
        return Ok((false, Value::Null));
    }
    let mut rows = serde_json::Deserializer::from_slice(&bytes).into_iter::<Value>();
    let mut links = vec![];
    for target in list(selectors)? {
        let r = rows.next().and_then(Result::ok).ok_or((31, 0))?;
        if r["v"] != *target
            || r["external_evidence"] != 0
            || list(&r["source"])?.len() != 3
            || list(&r["loaded"])?.len() != 4
            || !list(&r["source"])?.iter().all(|v| pin(v, 40))
            || !list(&r["loaded"])?.iter().all(|v| pin(v, 64))
        {
            return Err((31, 0));
        }
        links.push(json!([target, hash(&r), r["source"], r["loaded"]]))
    }
    if rows.next().is_some() {
        return Err((31, 0));
    }
    Ok((true, Value::Array(links)))
}

pub fn worker(expected: &str) -> R<Value> {
    let dir = root()?;
    execute(&dir, expected, |payload, slot| {
        if !current(&payload[1]) {
            return Err((31, 0));
        }
        let mut cmd = if payload[0] == 1 {
            let mut c = Command::new("cargo");
            c.args(["test", "--offline", "--locked"]);
            let jobs = list(&payload[3])?;
            let names = list(&schema()["classes"][0][2])?;
            if jobs.len() != names.len() {
                for k in jobs {
                    c.arg("--test").arg(names[n(k)? as usize].as_str().unwrap());
                }
            }
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("ecosystem/equivalence/held.sh");
            for k in list(&payload[3])? {
                c.arg(n(k)?.to_string());
            }
            c
        };
        if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
            cmd.env("CARGO_BUILD_JOBS", "1")
                .env("RUST_TEST_THREADS", "1");
        }
        cmd.stdin(Stdio::from(slot));
        let result = if payload[0] == 1 {
            (
                cmd.stdout(Stdio::from(std::io::stderr()))
                    .status()
                    .map_err(io)?
                    .success(),
                Value::Null,
            )
        } else {
            inspect(&mut cmd, &payload[3])?
        };
        if !current(&payload[1]) {
            return Err((31, 0));
        }
        Ok(result)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_queue_preserves_concurrent_arrivals_and_single_execution() {
        let p = std::env::temp_dir().join(format!("zyme-q-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
        let call = |v: Value| query(&p, v.as_array().unwrap()).unwrap();
        let ticket = |i| json!(["put", i, 1, "1".repeat(40), ["a".repeat(64)], [i]]);
        std::thread::scope(|s| {
            for i in 1..=8 {
                let f = &call;
                let v = ticket(i);
                s.spawn(move || f(v));
            }
        });
        let prior = call(json!(["next"]))[0][1].clone();
        let promoted = call(json!(["priority", 1, 255]))[0].clone();
        assert_eq!(promoted[2][4][0][0], 1);
        let anchor = call(json!(["feedback", 1, "duplicates", 2]));
        assert_eq!(call(json!(["feedback"])), anchor);
        if prior != promoted[1] {
            assert_eq!(
                execute(&p, prior.as_str().unwrap(), |_, _| panic!()),
                Err((31, 0))
            );
        }
        let done = execute(&p, promoted[1].as_str().unwrap(), |job, _| {
            assert_eq!(list(&job[3])?.len(), 8);
            assert!(exclusive(&p).is_err());
            call(ticket(9));
            Ok((true, Value::Null))
        })
        .unwrap();
        assert_eq!(done[3], "passed");
        assert_eq!(call(json!(["list"])).len(), 1);
        let pin = call(json!(["next"]))[0][1].clone();
        assert_eq!(
            execute(&p, pin.as_str().unwrap(), |_, _| Ok((false, Value::Null))).unwrap()[3],
            "failed"
        );
        assert_eq!(call(json!([]))[0], json!([0, null, 2, 1]));
        assert_eq!(
            execute(&p, pin.as_str().unwrap(), |_, _| panic!()),
            Err((31, 0))
        );
        fs::remove_dir_all(p).unwrap()
    }
}
