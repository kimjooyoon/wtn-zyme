pub fn native(priority: u8, program: &str, args: &[String]) -> R<i32> {
    if !matches!(program, "cargo" | "rustc" | "lean" | "lake" | "z3") {
        return Err((27, 0));
    }
    let root = root()?;
    let cwd = std::env::current_dir().map_err(io)?;
    let key = hash(&json!([cwd.as_os_str().as_encoded_bytes(), program, args]));
    let revision = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|p| p.status.success())
        .and_then(|p| String::from_utf8(p.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| pin(&json!(s), 40))
        .unwrap_or_else(|| "0".repeat(40));
    let (ticket, lease, path) = txn(&root, |(seq, pending, _, _, _)| {
        if pending.len() >= 128 {
            return Err((4, 128));
        }
        let id = *seq;
        let path = root.join(format!("owner-{id}"));
        let lease = open(&path)?;
        lease.try_lock().map_err(|_| (19, 0))?;
        pending.push(json!([id, priority, 0, revision, [key], [0]]));
        *seq = seq.checked_add(1).ok_or((4, 0))?;
        Ok((id, lease, path))
    })?;
    let result = (|| {
        let (slot, batch) = loop {
            let acquire = exclusive(&root);
            if let Err(e) = &acquire
                && *e != (19, 0)
            {
                return Err(*e);
            }
            if let Ok(slot) = acquire {
                let picked = txn(&root, |(_, pending, active, history, _)| {
                    let Some(i) = pending.iter().position(|t| t[0] == ticket) else {
                        return Err((36, 0));
                    };
                    let approved = pending
                        .iter()
                        .filter(|t| t[2] == 0)
                        .cloned()
                        .collect::<Vec<_>>();
                    let next = plan(&approved)?;
                    if next[2][4][0][0] != ticket {
                        return Ok(None);
                    }
                    if !active.is_null() {
                        remember(history, json!([62, active[1], active[2], "interrupted"]));
                    }
                    pending.remove(i);
                    *active = next.clone();
                    Ok(Some(next))
                })?;
                if let Some(next) = picked {
                    break (slot, next);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        };
        super::cache::queued(&cwd, program, args);
        let outcome = Command::new(program)
            .args(args)
            .stdin(Stdio::from(slot.try_clone().map_err(io)?))
            .env("CARGO_BUILD_JOBS", "1")
            .env("RUST_TEST_THREADS", "1")
            .status();
        let code = outcome.as_ref().ok().and_then(|s| s.code()).unwrap_or(1);
        txn(&root, |(_, _, active, history, _)| {
            if *active != batch {
                return Err((31, 0));
            }
            remember(
                history,
                json!([
                    62,
                    batch[1],
                    batch[2],
                    if code == 0 { "passed" } else { "failed" },
                    code
                ]),
            );
            *active = Value::Null;
            Ok(())
        })?;
        drop(slot);
        outcome.map_err(io)?;
        Ok(code)
    })();
    drop(lease);
    let _ = fs::remove_file(path);
    result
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
        if next[1] != expected || next[2].is_null() || next[2][0] == 0 {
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
    let mut origin = None;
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
        let pair = (&r["source"], &r["loaded"]);
        if let Some((a, b)) = &origin {
            if (a, b) != pair {
                return Err((31, 0));
            }
        } else {
            origin = Some((pair.0.clone(), pair.1.clone()));
        }
        let mut link = vec![
            target.clone(),
            json!(hash(&r)),
            r["source"].clone(),
            r["loaded"].clone(),
        ];
        if n(target)? >= 22 {
            let evidence = &r["confirmation"];
            if evidence["source"] != r["source"][2]
                || !pin(&evidence["policy"], 64)
                || !pin(&evidence["checks"]["sha256"], 64)
                || list(&evidence["metrics"])?.len() != if target == 23 { 3 } else { 2 }
                || serde_json::to_vec(evidence).unwrap().len() > 4096
            {
                return Err((31, 0));
            }
            link.push(evidence.clone());
        }
        links.push(Value::Array(link))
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
            if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
                c.arg("--no-fail-fast");
            }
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
            c.arg(match n(&payload[0])? {
                2 => "ecosystem/equivalence/held.sh",
                3 => "ecosystem/equivalence/confirm.sh",
                _ => return Err((31, 0)),
            });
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
