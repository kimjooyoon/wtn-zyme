mod archive;
mod award;
mod checkpoint;
mod history;
pub(crate) mod image;
mod ordered;
pub(crate) use checkpoint::coverage;
pub(crate) use history::guide as history_guide;
mod remote;
pub(crate) mod repeat;
mod snapshot;
#[cfg(test)]
mod tests;

use crate::{BTreeMap, BTreeSet, Graph, Result, Value, gate, hash, json, plan, replay};
use remote::Run;

type Bytes = BTreeMap<String, Vec<u8>>;

fn require(ok: bool, field: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(field.into()) }
}

fn get<'a>(map: &'a Bytes, name: &str) -> Result<&'a [u8]> {
    map.get(name)
        .map(Vec::as_slice)
        .ok_or("missing_file".into())
}

struct Proof {
    source: Value,
    artifact: Value,
    pending: Vec<String>,
    need: usize,
    total: usize,
    graph: Graph,
    controls: Value,
    submitted: BTreeSet<String>,
    stage_rows: usize,
}

fn inputs(observations: Option<&[u8]>) -> Result<(BTreeSet<String>, usize)> {
    let Some(raw) = observations else {
        return Ok((BTreeSet::new(), 0));
    };
    let v: Value = serde_json::from_slice(raw)?;
    let rows = v["rows"].as_array().ok_or("stage_rows")?.len();
    let mut targets = BTreeSet::new();
    if let Some(batches) = v.get("batches") {
        for b in batches.as_array().ok_or("target_batches")? {
            let id = b[0].as_str().ok_or("target_id")?;
            require(targets.insert(id.to_owned()), "duplicate_target")?;
        }
    }
    Ok((targets, rows))
}

pub(crate) fn pending(graph: &Graph, gate: &Value) -> Result<Vec<String>> {
    let batch = graph.pending_batch();
    let c = plan::catalog();
    let done = &graph.inventory.verified;
    require(
        gate["batch"] == batch.summary
            && gate["done"] == done.len()
            && gate["targets"] == c.order.len()
            && gate["effects"]
                .as_object()
                .is_some_and(|m| m.len() == done.len() && m.keys().all(|k| done.contains(k))),
        "batch",
    )?;
    let pending: Vec<_> = batch.ranks.iter().map(|&i| c.order[i].clone()).collect();
    Ok(pending)
}

fn replay_files(run: &Run, artifact: Value, files: &Bytes, repo: &Bytes) -> Result<Proof> {
    let raw = get(files, "62.json")?;
    let program = get(files, "plan.json")?;
    let review = get(files, "gate.json")?;
    let observations = files.get("plan-observations.json").map(Vec::as_slice);
    let mut paired = crate::native::duel::columns::samples::Index::default();
    let gate = gate::capture(
        raw,
        program,
        run.id,
        run.attempt,
        observations,
        Some(&mut paired),
    )?;
    require(
        gate["ready"] == true
            && gate["qualified"] == true
            && gate["rejected"] == json!({})
            && format!("{gate}\n").as_bytes() == review,
        "gate_replay",
    )?;
    let mut graph = replay::decode(raw, gate["graph"].as_str().ok_or("graph")?)?;
    let pins: Vec<[String; 3]> = serde_json::from_slice(get(repo, "ci/source.json")?)?;
    let mut expected = BTreeMap::from([("wtn-zyme".to_string(), run.sha.clone())]);
    for [name, _, rev] in pins {
        require(expected.insert(name, rev).is_none(), "duplicate_pin")?;
    }
    require(graph.repos == expected, "pinned_source")?;
    if repo.contains_key("ci/ledger-pairs.sh") {
        require(gate.get("ledger").is_some(), "missing_ledger_pairs")?;
        for (key, bytes) in crate::native::duel::proof_files() {
            require(get(repo, key)? == bytes, "pair_proof_source")?;
        }
        use crate::native::duel;
        for (marker, (file, model)) in duel::OPTIONAL_PROOFS {
            if graph.data.files.contains(marker) {
                require(get(repo, file)? == model, "review_proof_source")?;
            } else {
                require(!repo.contains_key(file), "unexpected_review_proof")?;
            }
        }
    } else {
        require(gate.get("ledger").is_none(), "unexpected_ledger_pairs")?;
    }
    gate::exact(&graph, program)?;
    gate::bind_review(&mut graph, &gate, &hash(review))?;
    graph.paired = paired;
    let pending = pending(&graph, &gate)?;
    let ids: &[String] = if gate["batch"]["action"] == "check" {
        &pending
    } else {
        &[]
    };
    let data = serde_json::from_slice(raw)?;
    checkpoint::check(files, repo, &data, &gate, ids)?;
    let mut controls = if let Some(f) = files.get("fixtures.json") {
        let summary: Value = serde_json::from_slice(f)?;
        let s = &summary["suite"];
        json!({"kind":"synthetic","ids":s["ids"],"cases":s["cases"],"digest":s["digest"],"overlap":summary["overlap"],"promote":false})
    } else {
        Value::Null
    };
    if graph
        .data
        .files
        .contains("wtn-zyme/src/relations/projection.rs")
    {
        crate::relations::projection::verify(&graph.data)?;
    }
    if let Some(summary) = award::verify(
        run,
        files,
        graph.data.files.contains("wtn-zyme/src/award.rs"),
        graph
            .data
            .files
            .contains("wtn-zyme/source/src/advance/image/inputs.rs"),
        graph.paired.host_recipe(),
    )? {
        controls["award"] = summary;
    }
    let need = gate["batch"]["minimum"].as_u64().ok_or("minimum")? as usize;
    let (mut submitted, stage_rows) = inputs(observations)?;
    submitted.extend(
        graph
            .trials
            .keys()
            .filter(|id| graph.inventory.verified.contains(*id))
            .cloned(),
    );
    Ok(Proof {
        source: run.source(),
        artifact,
        pending,
        need,
        total: plan::catalog().order.len(),
        graph,
        controls,
        submitted,
        stage_rows,
    })
}

fn load(run: &Run) -> Result<Proof> {
    let repo = remote::files(&run.sha)?;
    let (artifact, files) = archive::load(run)?;
    replay_files(run, artifact, &files, &repo)
}

fn compare(a: &Proof, b: &Proof) -> Result<Value> {
    require(
        a.source[0] != b.source[0]
            && a.source[1] != b.source[1]
            && a.artifact[0] != b.artifact[0]
            && a.total == b.total,
        "identity",
    )?;
    let left = &a.graph.inventory.verified;
    let right = &b.graph.inventory.verified;
    let lost: Vec<_> = left.difference(right).collect();
    let added = right.difference(left).count();
    let missing: Vec<_> = a.pending.iter().filter(|id| !right.contains(*id)).collect();
    let coverage = a
        .pending
        .iter()
        .filter(|id| b.submitted.contains(*id))
        .count();
    let tests: BTreeSet<_> = a
        .pending
        .iter()
        .flat_map(|id| b.graph.tests_for(id))
        .collect();
    let connected = a
        .pending
        .iter()
        .filter(|id| b.graph.tests_for(id).next().is_some())
        .count();
    let gap = a.pending.iter().find(|id| !b.submitted.contains(*id));
    let remaining = a.total.checked_sub(left.len()).ok_or("remaining")?;
    let need = remaining.div_ceil(5).max(a.need);
    let changed: BTreeSet<_> = a
        .graph
        .repos
        .keys()
        .chain(b.graph.repos.keys())
        .filter(|&k| k != "wtn-zyme" && a.graph.repos.get(k) != b.graph.repos.get(k))
        .collect();
    let drift: Vec<_> = b
        .graph
        .data
        .unresolved
        .difference(&a.graph.data.unresolved)
        .filter(|(_, r, _)| r == "revision")
        .collect();
    let hold: Vec<_> = [
        (remaining == 0, "idle"),
        (!lost.is_empty(), "regression"),
        (!changed.is_empty(), "review_pins"),
        (!drift.is_empty(), "new_revision"),
        (added < need, "minimum"),
        (!missing.is_empty(), "pending"),
    ]
    .into_iter()
    .filter_map(|(yes, key)| yes.then_some(key))
    .collect();
    let mut evidence = json!({"test_files":tests.len(),"linked":connected,"stage_rows":b.stage_rows,
        "submitted":b.submitted.len(),"selected_submitted":coverage,"selected_missing":a.pending.len()-coverage,
        "first_missing":gap,"input":"plan-observations.json#/batches"});
    if !b.graph.trials.is_empty() {
        evidence["next_batch"] = plan::admission::summary(&b.graph).ok_or("next_batch")?;
        evidence["trials"] = json!(b.graph.trials.len());
        evidence["selected_tried"] = json!(
            a.pending
                .iter()
                .filter(|id| b.graph.trials.contains_key(*id))
                .count()
        );
        if let Some(steps) = b.graph.ledger.as_ref().and_then(Value::as_array)
            && let Some(meta) = steps
                .iter()
                .find(|r| r[0] == "columns" && r[1] == "summary")
                .and_then(|r| r[2].get("screen"))
        {
            evidence["screen"] = json!([
                meta["paired"],
                meta["fixed_hold"],
                meta["compiler_only"],
                ["work", "screen"]
            ]);
        }
        evidence["trace"] = json!("plan-observations.json#/ledger/raw");
    }
    Ok(
        json!({"v":1,"from":a.source,"to":b.source,"receipts":[a.artifact,b.artifact],"remaining":remaining,
      "minimum":need,"resolved":added,"selected":a.pending.len(),"lost":lost.len(),"missing":missing.len(),
      "changed":changed,"unresolved":drift,"next":lost.first().or(missing.first()),"hold":hold,
      "evidence":evidence,
      "eligible":hold.is_empty(),"dispatch":false,"authority":[],"controls":b.controls}),
    )
}

fn pair(refs: &[String; 2], explicit: Option<[u64; 2]>) -> Result<[Run; 2]> {
    let read = |i: usize| match explicit {
        Some(ids) => Run::exact(i, &refs[i], ids[i]),
        None => Run::current(i, &refs[i]),
    };
    std::thread::scope(|s| {
        let a = s.spawn(|| read(0).map_err(|e| e.to_string()));
        let b = read(1);
        Ok([a.join().map_err(|_| "run")??, b?])
    })
}

pub(crate) fn comparison_epoch(epoch: &str, result: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(epoch, result))?))
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    if let [op, tail @ ..] = args
        && op == "11"
        && !matches!(tail, [id] if id.bytes().all(|b| b.is_ascii_digit()))
    {
        return award::entry(tail);
    }
    if let [op, tail @ ..] = args
        && op == "10"
    {
        return ordered::entry(tail);
    }
    if let [op, tail @ ..] = args
        && op == "9"
        && tail.len() != 1
    {
        let (aligned, report) = crate::change::alignment(tail)?;
        println!("{report}");
        return Ok(aligned);
    }
    if let [op, tail @ ..] = args
        && op == "8"
    {
        return repeat::entry(tail);
    }
    if let [op, request @ ..] = args
        && op.as_bytes() == [b'0' + history::OP]
    {
        return history::inspect(request);
    }
    if let [op, sha, id, dest] = args
        && op == "6"
    {
        return snapshot::entry(sha, id.parse()?, dest);
    }
    let (op, explicit) = match args {
        [] => (1, None),
        [o] if matches!(o.as_str(), "0" | "5" | "17") => (o.parse::<u8>()?, None),
        [a, b]
            if a != b
                && [a, b]
                    .iter()
                    .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())) =>
        {
            (1, Some([a.parse()?, b.parse()?]))
        }
        _ => return Err("args".into()),
    };
    let refs = remote::refs()?;
    if refs[0] == refs[1] {
        println!(
            "{}",
            json!({"v":1,"hold":["same_revision"],"eligible":false,"dispatch":false,"next":["wait"]})
        );
        return Ok(op == 0);
    }
    let runs = pair(&refs, explicit)?;
    let status = remote::status(&runs)?;
    if op == 0 || status["hold"] != json!([]) {
        if op == 17 {
            return Err("pending".into());
        }
        println!("{status}");
        return Ok(op == 0);
    }
    remote::ancestry(&refs)?;
    let base = load(&runs[0])?;
    let mut candidate = load(&runs[1])?;
    let result = compare(&base, &candidate)?;
    drop(base);
    require(remote::refs()? == refs, "stale_head")?;
    if op == 1 {
        println!("{result}");
        return Ok(result["eligible"] == true);
    }
    let graph = &mut candidate.graph;
    graph.epoch = comparison_epoch(&graph.epoch, &result)?;
    graph.comparison = Some(result);
    if op == 17 {
        crate::tool::serve(candidate.graph)
    } else {
        crate::serve(graph)
    }
}
