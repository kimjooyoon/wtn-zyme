use super::*;
use crate::native::duel;

const FILES: [&str; 3] = [
    "forecast-chain.json",
    "forecast-replies.json",
    "forecast-order.json",
];

struct Review {
    run: Run,
    artifact: Value,
    pins: [String; 3],
    record: Value,
}

impl Review {
    fn load(run: Run, repo: &Bytes) -> Result<Self> {
        require(
            run.state == "success" && run.id > 0 && run.attempt > 0,
            "order_run",
        )?;
        let list = remote::json_api(&format!("runs/{}/artifacts", run.id))?;
        let (artifact, files) = archive::fetch(archive::select(&run, &list)?, |zip| {
            archive::unpack_with(zip, |name| {
                if FILES.contains(&name) {
                    Some(16384)
                } else {
                    archive::limit(name)
                }
            })
        })?;
        let proof = replay_files(&run, artifact.clone(), &files, repo)?;
        require(
            proof
                .graph
                .data
                .files
                .contains("wtn-zyme/src/book/fused/history/sequence/order.rs"),
            "order_source",
        )?;
        let [a, b, c] = FILES.map(|f| get(&files, f));
        let raw = [a?, b?, c?];
        let [a, b, c] = raw.map(crate::record::record);
        let (a, b, record) = (a?, b?, c?);
        duel::order_review(
            get(&files, "62.json")?,
            run.id,
            run.attempt,
            get(&files, "plan-observations.json")?,
            [&a, &b, &record],
        )?;
        Ok(Self {
            run,
            artifact,
            pins: raw.map(hash),
            record,
        })
    }

    fn row(&self) -> Value {
        let v = &self.record;
        let m = &v["measure"];
        let stats = |a: &Value| json!([a[0][1], a[0][2], a[1][1], a[1][4]]);
        json!({
            "run":self.run.source(),"lane":self.run.lane,"artifact":self.artifact,"sha256":self.pins,
            "graph":v["basis"][0]["source"][0],"platform":v["basis"][1],"meter":v["basis"][3],
            "samples":m["wtn"]["pairs"],"costs":[stats(&m["wtn"]["baseline"]),stats(&m["131"]["baseline"]),stats(&m["wtn"]["candidate"])],
            "context_B":v.get("observation").map(|o| json!([o["reply_B"],o["report_B"]])),
            "eligible":m["eligible"],"hold":m["reasons"],"speed_1000x":m["speed_1000x"],"memory_1000x":m["memory_1000x"]
        })
    }

    fn recheck(&self) -> Result<()> {
        let r = &self.run;
        let fresh = Run::exact(r.lane, &r.sha, r.id)?;
        require(
            fresh.state == "success" && fresh.source() == r.source() && fresh.repo == r.repo,
            "order_stale",
        )
    }
}

fn pairs(v: &Value, offset: usize) -> Result<Vec<[u64; 6]>> {
    let a: Vec<[u64; 6]> = serde_json::from_value(v["control"]["samples"].clone())?;
    let b: Vec<[u64; 2]> = serde_json::from_value(v["samples"].clone())?;
    require(a.len() == b.len(), "order_pairs")?;
    Ok(a.into_iter()
        .zip(b)
        .map(|(x, y)| [x[0], x[1], x[offset], x[offset + 1], y[0], y[1]])
        .collect())
}

fn select(a: &Value, b: &Value) -> Result<Vec<&'static str>> {
    let mut hold = Vec::new();
    if a["basis"][0]["source"][0] != b["basis"][0]["source"][0] {
        hold.push("graph");
    }
    if a["basis"][1] != b["basis"][1] {
        hold.push("platform");
    }
    if a["tag"] != b["tag"] || a["control"]["oracle"] != b["control"]["oracle"] {
        hold.push("images_or_work");
    }
    let meter = &a["basis"][3][1];
    if !meter.is_string() || meter != &b["basis"][3][1] {
        hold.push("meter");
    }
    if a["control"]["pins"] != b["control"]["pins"] {
        hold.push("bridge_or_records");
    }
    if [a, b].iter().any(|v| v["candidate"] != 154) {
        hold.push("local_veto");
    }
    if hold.is_empty() {
        for (i, key) in [(2, "wtn"), (4, "131")] {
            let eligible =
                duel::repeated(&pairs(a, i)?, &pairs(b, i)?).is_some_and(|m| m["eligible"] == true);
            if !eligible {
                hold.push(key);
            }
        }
    }
    Ok(hold)
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    let refs = remote::refs()?;
    let runs = match args {
        [] => {
            require(refs[0] == refs[1], "order_revision")?;
            let [a, b] = pair(&refs, None)?;
            require(a.id != b.id && a.repo == b.repo, "order_identity")?;
            vec![a, b]
        }
        [index, sha, id] if matches!(index.as_str(), "0" | "1") => {
            let lane = index.parse::<usize>()?;
            let n = id.parse::<u64>()?;
            require(
                crate::span::revision(sha) && refs[lane] == *sha && n != 0 && n.to_string() == *id,
                "order_ref",
            )?;
            vec![Run::exact(lane, sha, n)?]
        }
        _ => return Err("args".into()),
    };
    let repo = remote::files(&runs[0].sha)?;
    let reviews = runs
        .into_iter()
        .map(|r| Review::load(r, &repo))
        .collect::<Result<Vec<_>>>()?;
    let hold = if let [a, b] = reviews.as_slice() {
        require(
            a.artifact[0] != b.artifact[0] && a.artifact[1] != b.artifact[1],
            "order_artifact",
        )?;
        select(&a.record, &b.record)?
    } else {
        vec!["one_run"]
    };
    for review in &reviews {
        review.recheck()?;
    }
    let live = remote::refs()?;
    require(
        reviews.iter().all(|r| live[r.run.lane] == r.run.sha),
        "order_head",
    )?;
    let v = json!({
        "v":1,"task":"wtn-zyme#wtn_commit_order","files":FILES,"scope":["prepared",16,768],
        "arms":["wtn.add+snapshot",131,154],"fields":["p50_ns","p95_ns","p50_peak_B","max_peak_B"],
        "runs":reviews.iter().map(Review::row).collect::<Vec<_>>(),
        "candidate":hold.is_empty().then_some(154),"hold":hold,
        "dispatch":false,"promote":false,"retry":false,"authority":[]
    });
    require(v.to_string().len() < 4096, "order_budget")?;
    println!("{v}");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn measured(delta: u64) -> Value {
        let wtn: Vec<_> = (0..31)
            .map(|i| [i, i % 2, 10000 + delta, 9000, 7000 + delta, 8000])
            .collect();
        let zy = vec![[1000 + delta, 2000]; 31];
        json!({"candidate":154,"basis":[{"source":["g"]},"arm64_linux","h",["wait4_child_ns_B","m",[1,9999999]]],"control":{"oracle":["wt"],"samples":wtn,"pins":["zy"]},"tag":"x","samples":zy})
    }
    #[test]
    fn promotion_filters_do_not_pool_independent_failures() {
        let a = measured(0);
        let b = measured(3);
        assert!(select(&a, &b).unwrap().is_empty());
        assert_eq!(select(&a, &a).unwrap(), ["wtn", "131"]);
        assert_eq!(select(&a, &measured(31)).unwrap(), ["wtn", "131"]);
        for (p, v, hold) in [
            ("/basis/1", json!("arm64_apple"), "platform"),
            ("/basis/0/source/0", json!("g2"), "graph"),
            ("/control/oracle/0", json!("other"), "images_or_work"),
            ("/tag", json!("other"), "images_or_work"),
            ("/candidate", Value::Null, "local_veto"),
            ("/basis/3", Value::Null, "meter"),
            ("/basis/3/1", json!("other"), "meter"),
            ("/control/pins/0", json!("other"), "bridge_or_records"),
            ("/control/samples/30/4", json!(1), "131"),
        ] {
            let mut bad = b.clone();
            *bad.pointer_mut(p).unwrap() = v;
            assert_eq!(select(&a, &bad).unwrap(), [hold]);
        }
    }
}
