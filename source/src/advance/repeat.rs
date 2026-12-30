use super::{Graph, Result, Value, gate, hash, json, plan, remote, require};
use crate::native::duel::columns::{optimize, samples::images::Compared};
use std::path::{Path, PathBuf};

pub(crate) mod batch;
mod cards;
pub(crate) mod execute;
pub(crate) mod limits;
pub(crate) mod read;
mod score;
pub(crate) mod strata;
#[cfg(test)]
mod tests;
mod view;
pub(crate) use view::{api, guide, query};
pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replication.smt2",
    include_bytes!("../../../proof/ledger/replication.smt2"),
);

pub(crate) struct Index {
    pub epoch: String,
    proof: Value,
    images: Compared,
    series: [cards::Cards; 3],
}

fn source(g: &Graph) -> Result<&Value> {
    let review = g.review.as_ref().ok_or("replica_review")?;
    let r = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .ok_or("replica_ledger")?;
    require(
        g.replica.is_none()
            && g.comparison.is_none()
            && r[0] == "source"
            && r[1][0] == review.source
            && r[1][1].as_u64().is_some_and(|v| v > 0)
            && r[1][2].as_u64().is_some_and(|v| v > 0)
            && r[1][3] == plan::catalog().anchor
            && matches!(r[2].as_str(), Some("arm64_apple" | "arm64_linux"))
            && crate::record::digest(&r[3])
            && g.data
                .nodes
                .contains(&format!("evidence/{}", review.digest)),
        "replica_origin",
    )?;
    Ok(r)
}

fn bind(g: [&Graph; 2], transport: &Value) -> Result<Value> {
    let [x, y] = g.map(source);
    let (x, y) = (x?, y?);
    let each = |s: &Value, graph: &Graph| {
        json!([
            s[1][1],
            s[1][2],
            graph.review.as_ref().unwrap().digest,
            s[3]
        ])
    };
    let a = each(x, g[0]);
    let b = each(y, g[1]);
    require(
        x[1][0] == y[1][0]
            && g[0].repos == g[1].repos
            && x[2] == y[2]
            && x[1][3] == y[1][3]
            && a[0] != b[0]
            && a[2] != b[2]
            && a[3] != b[3],
        "replica_scope",
    )?;
    Ok(json!([
        g[0].repos.get("wtn-zyme").ok_or("replica_repo")?,
        x[1][0],
        x[2],
        a,
        b,
        transport,
        hash(PROOF.1)
    ]))
}

fn join(left: &mut Graph, right: &Graph, transport: Value) -> Result<()> {
    let g = [&*left, right];
    let proof = bind(g, &transport)?;
    let mut binding = json!([
        "zyme.replicate.4",
        left.epoch,
        proof,
        hash(limits::PROOF.1),
        hash(execute::PROOF.1),
        hash(strata::PROOF.1)
    ]);
    let reads = read::enabled(g)?;
    if reads {
        binding[0] = "zyme.replicate.5".into();
        binding
            .as_array_mut()
            .unwrap()
            .push(hash(read::PROOF.1).into());
    }
    let batches = batch::enabled(g, reads)?;
    if batches {
        binding[0] = "zyme.replicate.6".into();
        binding
            .as_array_mut()
            .unwrap()
            .push(hash(batch::PROOF.1).into());
    }
    let epoch = score::identity(&binding)?;
    let images = Compared::between(&left.paired, &right.paired).ok_or("replica_images")?;
    let mut series = [
        cards::trials(g, &images)?,
        cards::previews(g, &images)?,
        cards::ledger(g, &images)?,
    ];
    if reads {
        read::extend(g, &images, &mut series[2])?;
    }
    if batches {
        batch::extend(g, &images, &mut series[2])?;
    }
    let node = format!("replication/{epoch}");
    left.data.nodes.insert(node.clone());
    for side in [3, 4] {
        let key = format!("evidence/{}", proof[side][2].as_str().ok_or("replica_pin")?);
        left.data.nodes.insert(key.clone());
        left.data.link(&node, "observed_on", &key);
    }
    for file in [
        batch::FILE,
        batch::TEST,
        batch::MODEL,
        read::FILE,
        read::TEST,
        read::MODEL,
        FILE,
        execute::FILE,
        "wtn-zyme/proof/ledger/replica_execute.smt2",
        "wtn-zyme/source/src/advance/repeat/execute/tests.rs",
        "wtn-zyme/source/src/native/duel/columns/optimize/compiler.rs",
        "wtn-zyme/source/src/native/duel/columns/optimize.rs",
        "wtn-zyme/source/src/native/duel/columns/program.rs",
        "wtn-zyme/source/src/query.rs",
        "wtn-zyme/source/src/tool.rs",
        "wtn-zyme/source/src/main.rs",
        "wtn-zyme/src/preview.rs",
        strata::FILE,
        "wtn-zyme/proof/ledger/replica_strata.smt2",
        "wtn-zyme/source/src/advance/repeat/strata/tests.rs",
        "wtn-zyme/source/src/native/duel/choice.rs",
        limits::FILE,
        "wtn-zyme/proof/ledger/replica_limits.smt2",
        "wtn-zyme/source/src/native/duel/columns/samples/images/tests.rs",
        "wtn-zyme/source/src/advance/repeat/limits/tests.rs",
        "wtn-zyme/ci/source.sh",
        "wtn-zyme/ci/pair-root.sh",
        "wtn-zyme/source/src/native/duel/columns/samples/images.rs",
        "wtn-zyme/source/src/advance/repeat/cards.rs",
        "wtn-zyme/source/src/advance/repeat/score.rs",
        "wtn-zyme/source/src/advance/repeat/view.rs",
        "wtn-zyme/source/src/advance/repeat/tests.rs",
        "wtn-zyme/proof/ledger/replication.smt2",
    ] {
        if left.data.files.contains(file) {
            left.data.link(&node, "checked_by", file)
        }
    }
    left.replica = Some(Box::new(Index {
        epoch,
        proof,
        images,
        series,
    }));
    Ok(())
}

fn pinned(dir: &str, key: &str, pin: &str) -> Result<Graph> {
    let path = Path::new(dir).join("62.json");
    let mut g = crate::replay::load(&path, key)?;
    gate::attach(&mut g, path.to_str().ok_or("replica_path")?, dir, pin, None)?;
    Ok(g)
}

pub(crate) fn attach(left: &mut Graph, dir: &str, pin: &str) -> Result<()> {
    let key = left.review.as_ref().ok_or("replica_main")?.source.as_str();
    let other = pinned(dir, key, pin)?;
    join(left, &other, json!(["host_pins"]))
}

pub(super) fn online<T>(
    extract: impl Fn(&super::Proof, &super::Bytes) -> Result<T>,
) -> Result<(Graph, [T; 2])> {
    let refs = remote::refs()?;
    require(refs[0] == refs[1], "replica_different_revision")?;
    let lanes = super::pair(&refs, None)?;
    require(
        lanes[0].id != lanes[1].id
            && lanes[0].repo == lanes[1].repo
            && lanes
                .iter()
                .all(|r| r.state == "success" && r.id != 0 && r.attempt != 0),
        "replica_runs",
    )?;
    let repo = remote::files(&refs[0])?;
    let load = |i: usize| -> Result<(super::Proof, T)> {
        let r = &lanes[i];
        let (item, files) = super::archive::load(r)?;
        let proof = super::replay_files(r, item, &files, &repo)?;
        let value = extract(&proof, &files)?;
        Ok((proof, value))
    };
    let (mut a, x) = load(0)?;
    let (b, y) = load(1)?;
    require(
        a.artifact[0] != b.artifact[0] && a.artifact[1] != b.artifact[1],
        "replica_artifacts",
    )?;
    join(
        &mut a.graph,
        &b.graph,
        json!(["github", a.artifact, b.artifact]),
    )?;
    for run in lanes {
        let now = remote::Run::exact(run.lane, &run.sha, run.id)?;
        require(
            now.repo == run.repo && now.state == "success" && now.source() == run.source(),
            "replica_stale",
        )?;
    }
    require(remote::refs()? == refs, "replica_moved")?;
    Ok((a.graph, [x, y]))
}

fn mode(args: &[String]) -> bool {
    match args {
        [] => true,
        [op] => matches!(op.as_str(), "5" | "17"),
        [op, id, code, answer, rest @ ..] => {
            matches!(op.as_str(), "84" | "85")
                && !id.is_empty()
                && [code, answer].iter().all(|s| {
                    s.parse::<usize>()
                        .is_ok_and(|n| (1..=8 << 20).contains(&n) && n.to_string() == **s)
                })
                && if op == "84" {
                    rest.is_empty() || matches!(rest,[m] if m=="1")
                } else {
                    matches!(rest,[view,input] if matches!(view.as_str(), "0"|"5"|"17")
                        && !input.is_empty() && (input != "-" || view == "0"))
                }
        }
        _ => false,
    }
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    let (g, tail) = if let [origin, dir, key, gate, other, pin, tail @ ..] = args
        && origin == "0"
    {
        require(mode(tail), "replica_arguments")?;
        let mut g = pinned(dir, key, gate)?;
        attach(&mut g, other, pin)?;
        (g, tail)
    } else {
        require(
            mode(args) && !args.first().is_some_and(|a| a == "85"),
            "replica_arguments",
        )?;
        (online(|_, _| Ok(()))?.0, args)
    };
    let index = g.replica.as_deref().ok_or("replica_missing")?;
    match tail {
        [] => {
            println!("{}", index.summary());
            Ok(true)
        }
        [op] if op == "5" => crate::serve(&g),
        [op] if op == "17" => crate::tool::serve(g),
        [op, rest @ ..] if matches!(op.as_str(), "84" | "85") => {
            let row = index.series[1]
                .get(&rest[0])
                .and_then(|c| c.program.as_ref())
                .ok_or("replica_program")?;
            let bin = std::env::var_os("ZYME")
                .map(PathBuf::from)
                .unwrap_or_else(|| "target/debug/wtn-zyme".into());
            if op == "85" {
                execute::open(&g, index, &bin, row, rest)
            } else {
                optimize::write(&bin, row, rest)
            }
        }
        _ => Err("replica_arguments".into()),
    }
}
