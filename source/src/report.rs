use crate::{Graph, Result, Value, hash, json};
pub(crate) mod bundle;
pub(crate) mod claim;
pub(crate) mod fold;
mod period;
pub(crate) mod prefix;
pub(crate) mod retained;

fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err("report".into()) }
}

fn zip(v: &Value, job: usize, attempt: u64) -> bool {
    v.as_array().is_some_and(|r| r.len() == 3)
        && v[0].as_u64().is_some_and(|n| n > 0)
        && v[1]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        && ["z", "l"]
            .iter()
            .any(|lane| v[2] == format!("z5-{lane}{job}-{attempt}"))
}

fn metric(row: &Value, i: usize) -> Result<(bool, bool)> {
    let mut pair = [[0_u64; 4]; 2];
    for (s, key) in ["before", "after"].iter().enumerate() {
        pair[s] = serde_json::from_value(row[key][i].clone())?;
        let [lo, mid, hi, spread] = pair[s];
        require(
            0 < lo
                && lo <= mid
                && mid <= hi
                && hi < 1 << 39
                && spread == ((hi - lo) * 10000).div_ceil(lo),
        )?;
    }
    let [a, b] = pair;
    let stable = a[3].max(b[3]) <= 300;
    let safe = b[2] <= a[0];
    let gain = b[2] * 100 < a[0] * 97;
    require(
        row["stable"][i] == stable
            && row["no_loss"][i] == safe
            && row["gains"][i] == gain
            && row["median_1000x"][i] == (a[1] / b[1] >= 1000),
    )?;
    Ok((safe && stable, gain))
}

fn decision(p: &Value) -> Result<()> {
    require(
        p["v"] == 1
            && p["pairs"] == 31
            && p["limit_bp"] == 300
            && p["profile"] == "new_process_separate_rss"
            && p["order"] == "alternating_first_wtn"
            && p["scope"] == "matched.witness.1"
            && p["metrics"] == json!(["elapsed_ns", "peak_rss_B"])
            && p["fields"] == json!(["min", "p50", "max", "spread_bp"])
            && p["work"] == json!([1028, 66])
            && p["dispatch"] == false
            && p["retry"] == false
            && p["rejected"] == 9
            && p["rows"].as_array().is_some_and(|r| r.len() == 2),
    )?;
    for (k, op) in ["wtn.add", "wtn.snapshot"].iter().enumerate() {
        let r = &p["rows"][k];
        let (a, g) = metric(r, 0)?;
        let (b, h) = metric(r, 1)?;
        let mode = r["mode"].as_u64().ok_or("mode")?;
        require(
            r["op"] == *op
                && [70, 72].contains(&(mode.saturating_sub(k as u64)))
                && r["choice"] == if a && b && (g || h) { mode } else { 0 },
        )?;
        for i in 0..2 {
            let before = r["before"][i][0].as_u64().ok_or("before")?;
            let after = r["after"][i][2].as_u64().ok_or("after")?;
            require(r["met_1000x"][i] == (a && b && before / after >= 1000))?;
        }
    }
    Ok(())
}

pub fn attach(g: &mut Graph, gate: &Value, bytes: &[u8], pin: &str) -> Result<()> {
    require(hash(bytes) == pin)?;
    let report: Value = serde_json::from_slice(bytes)?;
    let sha = g.repos.get("wtn-zyme").ok_or("repo")?;
    let attempt = gate["attempt"].as_u64().ok_or("attempt")?;
    let artifacts = &report["artifacts"];
    let peers: Value = serde_json::from_str(include_str!("../../ci/peers.json"))?;
    let expected: Value = serde_json::from_str(include_str!("../../ci/bulk.json"))?;
    require(
        report["v"] == 1
            && report["authority"] == json!([])
            && report["promote"] == false
            && report["source"] == json!([sha, gate["run"], attempt])
            && report["binding"]
                == json!({"run":gate["run"],"attempt":attempt,"graph":gate["graph"],"plan":gate["plan"]})
            && artifacts.as_array().is_some_and(|a| a.len() == 2)
            && zip(&artifacts[0], 0, attempt)
            && zip(&artifacts[1], 2, attempt)
            && artifacts[0][0] != artifacts[1][0]
            && report["execution"] == expected
            && report["peer"] == peers[0]
            && matches!(
                report["host"][1].as_str(),
                Some("aarch64-unknown-linux-gnu" | "aarch64-apple-darwin")
            ),
    )?;
    decision(&report["paired"])?;
    let mut measured = vec!["wtn-zyme#view_costs".to_owned()];
    for (name, key) in [(fold::NAME, "fold"), (fold::CYCLE, "cycle")] {
        if g.data.nodes.contains(name) {
            fold::verify(key, &report[key])?;
            measured.push(name.to_owned());
        } else {
            require(report.get(key).is_none())?;
        }
    }
    period::attach(g, &report, &mut measured)?;
    prefix::verify(g, &report)?;
    retained::attach(g, &report, &mut measured)?;
    crate::plan::fixtures::attach(g, &report)?;
    let ids: Vec<_> = g
        .data
        .edges
        .iter()
        .filter(|(_, label, _)| label == "task_name")
        .map(|(id, _, _)| id.to_owned())
        .collect();
    require(
        expected["vectors"]["accepted"] == ids.len()
            && expected["vectors"]["rejected"] == ids.len(),
    )?;
    let bundled = g.data.nodes.contains(bundle::KEY);
    if bundled {
        require(g.data.nodes.contains(bundle::MEASURE))?;
        bundle::verify(&report["bundle"], &expected["vectors"])?;
        measured.extend([bundle::KEY.to_owned(), bundle::MEASURE.to_owned()]);
    } else {
        require(report.get("bundle").is_none())?;
    }
    let stream = g.data.nodes.contains(bundle::STREAM);
    if stream {
        require(
            bundled && g.data.nodes.contains(bundle::COST) && g.data.nodes.contains(bundle::REUSE),
        )?;
        bundle::verify_stream(&report["stream"], &report["bundle"])?;
        measured.extend([bundle::STREAM.to_owned(), bundle::COST.to_owned()]);
    } else {
        require(report.get("stream").is_none())?;
    }
    let source = format!("run/{}/{attempt}", gate["run"]);
    for (i, mut subjects) in [ids, measured].into_iter().enumerate() {
        let node = format!("{source}/{}", artifacts[i][0]);
        g.data.nodes.insert(node.clone());
        if i == 1 && g.data.nodes.contains(prefix::NAME) {
            g.data.link(prefix::NAME, "exercised_by", &node);
        }
        if i == 1 && g.data.nodes.contains(retained::KEYS[0]) {
            for id in &retained::KEYS[..2] {
                g.data.link(id, "exercised_by", &node);
            }
        }
        if i == 0 && bundled {
            g.data.link(bundle::KEY, "exercised_by", &node);
        }
        if i == 0 && stream {
            for name in [bundle::STREAM, bundle::REUSE] {
                g.data.link(name, "exercised_by", &node);
            }
        }
        for id in subjects.drain(..) {
            g.data.link(
                &id,
                if i == 0 {
                    "exercised_by"
                } else {
                    "measured_by"
                },
                &node,
            );
        }
    }
    claim::attach(g, &report, gate)?;
    g.epoch = hash(format!("{}:{pin}", g.epoch).as_bytes());
    g.report = Some(report);
    Ok(())
}

pub fn rows(g: &Graph, costs: bool) -> Vec<Value> {
    let Some(report) = &g.report else {
        return vec![json!([
            "unbound",
            "report.json",
            "sha256",
            ["sh", "ci/record.sh", "run", "report"]
        ])];
    };
    let slot = usize::from(costs);
    let mut out = vec![json!([
        "source",
        report["source"],
        report["artifacts"][slot]
    ])];
    if costs {
        let p = &report["paired"];
        out.push(json!([
            "matched",
            report["peer"],
            p["work"],
            p["pairs"],
            p["scope"],
            p["profile"]
        ]));
        out.push(json!(["host", report["host"]]));
        out.push(json!([
            "op",
            "metric",
            "mode",
            "choice",
            p["fields"],
            "before",
            "after",
            "stable",
            "no_loss",
            "met_1000x"
        ]));
        for k in 0..2 {
            let r = &p["rows"][k];
            for i in 0..2 {
                out.push(json!([
                    r["op"],
                    p["metrics"][i],
                    r["mode"],
                    r["choice"],
                    p["fields"],
                    r["before"][i],
                    r["after"][i],
                    r["stable"][i],
                    r["no_loss"][i],
                    r["met_1000x"][i]
                ]));
            }
        }
    } else {
        let e = &report["execution"];
        let v = &e["vectors"];
        let r = &e["original"];
        let c = &e["crash"];
        out.push(json!([
            "task",
            "accepted",
            v["accepted"],
            "rejected",
            v["rejected"],
            "promote",
            false
        ]));
        out.push(json!([
            "wtn.read",
            r["source"],
            r["cases"],
            r["visible"],
            r["withheld"],
            r["wtn_calls"],
            r["zyme_calls"]
        ]));
        out.push(json!([
            "recovery",
            c["scope"],
            c["comparisons"],
            c["equalities"],
            c["refinement"],
            c["model"]
        ]));
        if let Some(s) = e.get("spans") {
            out.push(json!([
                "append",
                s["scope"],
                s["cuts"],
                s["replies"],
                s["refinement"],
                s["model"]
            ]));
        }
        if let Some(a) = r.get("append") {
            out.push(json!([
                "wtn.append",
                a["source"],
                a["added"],
                a["snapshot_reads"],
                a["cuts"],
                a["refusals"],
                a["zyme_calls"]
            ]));
        }
        if let Some(a) = e.get("race") {
            out.push(json!([
                "race",
                a["scope"],
                a["writers"],
                a["schedules"],
                a["commits"],
                a["conflicts"],
                a["refinement"],
                a["model"]
            ]));
        }
        out.push(json!(["evidence", "ci/bulk.json", v["hashes"]["vectors"]]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Graph, Value, Value) {
        let mut g = Graph::default();
        g.repos.insert("wtn-zyme".to_owned(), "a".repeat(40));
        let e: Value = serde_json::from_str(include_str!("../../ci/bulk.json")).unwrap();
        let peers: Value = serde_json::from_str(include_str!("../../ci/peers.json")).unwrap();
        for i in 0..e["vectors"]["accepted"].as_u64().unwrap() {
            g.data
                .link(&format!("f{i}"), "task_name", &format!("task/{i}"));
        }
        let rows=["wtn.add","wtn.snapshot"].into_iter().enumerate().map(|(k,op)|json!({
           "op":op,"mode":70+k,"choice":70+k,
           "before":[[100,100,100,0],[200,200,200,0]],"after":[[50,50,50,0],[200,200,200,0]],
           "gains":[true,false],"stable":[true,true],"no_loss":[true,true],
           "median_1000x":[false,false],"met_1000x":[false,false]
        })).collect::<Vec<_>>();
        let b = json!({"run":88,"attempt":1,"graph":"abc","plan":"def"});
        let p = json!({"v":1,"source":["a".repeat(40),88,1],"authority":[],"promote":false,
            "binding":b,"execution":e,"peer":peers[0],"host":[1,"aarch64-apple-darwin"],
            "artifacts":[[12,format!("sha256:{}","e".repeat(64)),"z5-z0-1"],
                         [14,format!("sha256:{}","f".repeat(64)),"z5-z2-1"]],
            "paired":{"v":1,"pairs":31,"dispatch":false,"retry":false,
            "scope":"matched.witness.1","profile":"new_process_separate_rss","order":"alternating_first_wtn",
            "work":[1028,66],"rejected":9,"metrics":["elapsed_ns","peak_rss_B"],"limit_bp":300,
            "fields":["min","p50","max","spread_bp"],"rows":rows}});
        (g, b, p)
    }

    #[test]
    fn attaching_observations_does_not_promote_or_authorize() {
        let (mut g, b, p) = sample();
        assert_eq!(rows(&g, false)[0][0], "unbound");
        let bytes = serde_json::to_vec(&p).unwrap();
        assert!(attach(&mut g, &b, &bytes, "x").is_err());
        attach(&mut g, &b, &bytes, &hash(&bytes)).unwrap();
        assert_eq!(rows(&g, true).len(), 8);
        assert_eq!(rows(&g, false)[1][0], "task");
        assert!(g.inventory.verified.is_empty());
        assert!(
            g.data
                .edges
                .contains(&("f2".into(), "exercised_by".into(), "run/88/1/12".into()))
        );
        assert!(g.data.edges.contains(&(
            "wtn-zyme#view_costs".into(),
            "measured_by".into(),
            "run/88/1/14".into()
        )));
    }

    #[test]
    fn reject_wrong_scope_even_with_a_new_file_digest() {
        for (path, value) in [
            ("/source/1", json!(87)),
            ("/artifacts/1/2", json!("z5-z0-1")),
            ("/execution/vectors/accepted", json!(1)),
            ("/binding/attempt", json!(2)),
            ("/paired/rows/1/choice", json!(0)),
            ("/paired/rows/0/met_1000x/0", json!(true)),
            ("/paired/rows/0/before/0/0", json!(0)),
            ("/paired/rows/0/after/0/3", json!(500)),
            ("/paired/rows/1/after/1/2", json!(205)),
            ("/paired/dispatch", json!(true)),
            ("/paired/rows/0/after/0/0", json!(u64::MAX)),
            ("/promote", json!(true)),
        ] {
            let (mut g, b, mut p) = sample();
            *p.pointer_mut(path).unwrap() = value;
            let bytes = serde_json::to_vec(&p).unwrap();
            assert!(attach(&mut g, &b, &bytes, &hash(&bytes)).is_err(), "{path}");
            assert!(g.report.is_none());
        }
    }
}
