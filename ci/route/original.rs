use super::{Command, Value, archive, json, remote};
use std::{env, time::Duration};

fn hex(v: &Value, n: usize) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

fn receipt(g: &Value, run: &remote::Run, art: &Value) -> Option<Value> {
    let source = run.source();
    let ledger = g["ledger"].as_array()?;
    let mut matches = ledger
        .iter()
        .filter(|row| row[0] == "scale" && row[1] == "original");
    let stamp = &matches.next()?[2];
    if matches.next().is_some()
        || g["ready"] != true
        || g["qualified"] != true
        || g["rejected"] != json!({})
        || g["repo"]["wtn-zyme"] != source[0]
        || g["run"] != source[1]
        || g["attempt"] != source[2]
        || run.state != "success"
        || ledger.first()?[0] != "source"
        || ledger.first()?[1][1] != source[1]
        || ledger.first()?[1][2] != source[2]
        || ledger.first()?[1][0] != g["graph"]
        || stamp["measurement_reuse"] != false
        || stamp["retest"] != true
        || stamp["dispatch"] != false
        || stamp["pin"] != g["repo"]["wtn"]
    {
        return None;
    }
    let pair = stamp["binaries"].as_array()?;
    if pair.len() != 2 || pair[0] == pair[1] || pair.iter().any(|s| hex(s, 64).is_none()) {
        return None;
    }
    let digest = art[1].as_str()?.strip_prefix("sha256:")?;
    hex(&json!(digest), 64)?;
    Some(json!([
        source,
        remote::number(&art[0]).ok()?,
        digest,
        hex(&stamp["key"], 64)?,
        remote::number(&stamp["issued_s"]).ok()?,
        pair
    ]))
}

fn fetch(lane: usize, previous: &str, repo: u64) -> Option<Value> {
    let run = remote::Run::current(lane, previous).ok()?;
    if run.repo != repo || run.state != "success" {
        return None;
    }
    let (artifact, files) = archive::load(&run).ok()?;
    let gate = serde_json::from_slice::<Value>(files.get("gate.json")?).ok()?;
    let seal = receipt(&gate, &run, &artifact)?;
    let latest = remote::Run::exact(lane, previous, run.id).ok()?;
    (latest.repo == run.repo && latest.state == "success" && latest.attempt == run.attempt)
        .then_some(seal)
}

fn host() -> Option<(usize, String, u64)> {
    if env::var("GITHUB_ACTIONS").ok()? != "true"
        || env::var("GITHUB_EVENT_NAME").ok()? != "push"
        || env::var("GITHUB_REPOSITORY").ok()? != remote::REPO
        || env::var_os("GH_TOKEN").is_none()
    {
        return None;
    }
    let branch = env::var("GITHUB_REF").ok()?;
    let lane = remote::BRANCHES
        .iter()
        .position(|b| branch == format!("refs/heads/{b}"))?;
    let previous = env::var("ZYME_BEFORE").ok()?;
    hex(&json!(previous), 40)?;
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .arg("--no-replace-objects")
            .args(args)
            .env_remove("GH_TOKEN")
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).ok())?
    };
    if git(&["rev-parse", "HEAD"])?.trim() != env::var("GITHUB_SHA").ok()? {
        return None;
    }
    let head = git(&["cat-file", "-p", "HEAD"])?;
    let mut parents = head
        .lines()
        .take_while(|s| !s.is_empty())
        .filter_map(|s| s.strip_prefix("parent "));
    if parents.next() != Some(&previous) || parents.next().is_some() {
        return None;
    }
    Some((
        lane,
        previous,
        env::var("GITHUB_REPOSITORY_ID").ok()?.parse().ok()?,
    ))
}

pub(super) fn read() -> Option<Value> {
    let (lane, previous, repo) = host()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send(fetch(lane, &previous, repo));
    });
    rx.recv_timeout(Duration::from_secs(12)).ok()?
}

#[test]
fn binding_rejects_other_runs_revisions_and_incomplete_ticks() {
    let r = remote::Run {
        sha: "a".repeat(40),
        lane: 1,
        id: 350,
        attempt: 2,
        repo: 22,
        state: "success".into(),
    };
    let row = json!(["scale","original",{"dispatch":false,"measurement_reuse":false,"retest":true,
        "issued_s":720,"key":"b".repeat(64),"binaries":["c".repeat(64),"d".repeat(64)],"pin":"e".repeat(40)}]);
    let mut g = json!({"ready":true,"qualified":true,"rejected":{},"repo":{"wtn-zyme":r.sha,"wtn":"e".repeat(40)},
        "graph":"x","run":350,"attempt":2,"ledger":[["source",["x",350,2]],row]});
    let art = json!([1, format!("sha256:{}", "1".repeat(64))]);
    let ticket = receipt(&g, &r, &art).unwrap();
    assert_eq!(ticket[0], r.source());
    for path in [
        "/qualified",
        "/ready",
        "/rejected",
        "/repo/wtn-zyme",
        "/repo/wtn",
        "/attempt",
        "/run",
        "/ledger/0/1/0",
        "/ledger/1/2/binaries/0",
        "/ledger/1/2/issued_s",
        "/ledger/1/2/retest",
        "/ledger/1/2/measurement_reuse",
        "/ledger/1/2/key",
    ] {
        let mut bad = g.clone();
        *bad.pointer_mut(path).unwrap() = Value::Null;
        assert!(receipt(&bad, &r, &art).is_none(), "{path}");
    }
    g["ledger"].as_array_mut().unwrap().push(row);
    assert!(receipt(&g, &r, &art).is_none());
}
