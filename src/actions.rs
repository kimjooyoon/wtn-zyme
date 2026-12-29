use crate::{
    R, compile,
    library::{array, hash},
};
use serde_json::{Value, json};
use std::sync::OnceLock;

pub(crate) mod claim;
pub(crate) mod cost;
pub(crate) mod index;
pub(crate) mod lane;
pub(crate) mod original;
pub(crate) mod phases;
pub(crate) mod place;
pub(crate) mod references;
pub mod span;

pub(super) fn query(args: &[Value]) -> Option<R<Value>> {
    Some(match args {
        [v, windows] if v == 2 => place::select(windows),
        [v, scope, raw, receipt] if v == 5 => references::reuse(scope, raw, receipt),
        [v, x, y] => match v.as_u64()? {
            3 => phases::compare(x, y),
            4 => references::review(x, y),
            6 => index::select(x, y),
            7 => original::select(x, y),
            8 => span::select(x, y).ok_or((27, 2)),
            9 => claim::select(x, y),
            10 => lane::select(x, y).ok_or((27, 2)),
            _ => return None,
        },
        [current, baseline] => cost::rank(current, baseline),
        _ => return None,
    })
}

pub(super) fn ops() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../ci/ops.json")).unwrap())
}

pub(super) fn emit(src: &Value, params: &Value, checks: bool) -> R<Value> {
    let src = crate::session::bytes(src)?;
    let p = compile(&src)?;
    if p.effects() != 2
        || p.graph.roots.len() > 8
        || (checks && p.graph.roots.len() != 1)
        || p.graph.roots.iter().any(|r| !matches!(r[0], 1 | 3))
    {
        return Err((26, 0));
    }
    let values = crate::session::numbers(params, p.arity())?;
    let mut jobs = serde_json::Map::new();
    let mut dag = vec![];
    let mut profile = None;
    for (i, child) in p.eval_with(&values, &[])?.iter().enumerate() {
        let code = crate::session::bytes(&child[1])?;
        let stage = compile(&code)?;
        if stage.arity() != 0 || stage.effects() != 0 || stage.graph.roots.iter().any(|r| r[0] != 0)
        {
            return Err((26, i));
        }
        let mut k = stage.kernel()?;
        let &[minutes, mask, ref actions @ ..] = k.apply(&[])? else {
            return Err((35, i));
        };
        if !(1..=45).contains(&minutes)
            || mask >= 1 << i
            || actions.first() != Some(&0)
            || actions.len() > 32
            || (checks && actions != [0, 1, 2, 4, 5, 39, 13])
            || (!checks && actions.contains(&39))
        {
            return Err((35, i));
        }
        let native = actions.contains(&32);
        if profile.replace(native).is_some_and(|prior| prior != native)
            || (native
                && (!actions.contains(&24)
                    || actions
                        .iter()
                        .any(|id| !matches!(id, 0..=5 | 8 | 13 | 24 | 28 | 32..=38 | 40))))
        {
            return Err((35, i));
        }
        let mut state = 0u64;
        let mut steps = vec![];
        for &id in actions {
            let spec = array(ops(), 0)?
                .get(usize::try_from(id).map_err(|_| (35, i))?)
                .ok_or((35, i))?;
            let need = spec[1].as_u64().ok_or((35, i))?;
            let set = spec[2].as_u64().ok_or((35, i))?;
            if spec[0] != id || need & !state != 0 || state & (set | 8192) != 0 {
                return Err((35, i));
            }
            if let Some(phases) = spec[3].get("phases") {
                let phases = array(phases, i)?;
                if id == 40 {
                    steps.extend(references::steps());
                }
                if !(1..=32).contains(&phases.len()) {
                    return Err((35, i));
                }
                for (j, phase) in phases.iter().enumerate() {
                    let [tag, command] = array(phase, i)? else {
                        return Err((35, i));
                    };
                    let tag = tag
                        .as_str()
                        .filter(|s| {
                            !s.is_empty()
                                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
                        })
                        .ok_or((35, i))?;
                    let cmd = command.as_str().ok_or((35, i))?;
                    let cmd = if checks && id == 5 && tag == "test" {
                        "sh ci/queue.sh"
                    } else if native && id == 5 && tag == "test" {
                        "sh ci/queue.sh native"
                    } else if id == 3 && tag == "release" && native {
                        "cargo build --release --locked --bin wtn-zyme --example evidence"
                    } else if id == 3 && tag == "release" && !actions.contains(&7) {
                        "cargo build --release --locked --bin wtn-zyme"
                    } else {
                        cmd
                    };
                    let key = match (id, j, tag) {
                        (40, 0, "recovery.pair") => 1095,
                        (40, _, _) | (34, 7.., _) => return Err((35, i)),
                        _ => id * 32 + j as u64,
                    };
                    let mut step = if checks {
                        json!({"name":tag,"run":cmd})
                    } else {
                        json!({"name":tag,"env":{"ZYME_PHASE":cmd},"run":format!("sh ci/observe.sh {key} {tag}")})
                    };
                    if spec[3]["extended"] == true {
                        step["if"] =
                            json!("github.event_name == 'workflow_dispatch' && inputs.extended");
                    }
                    if checks && id == 5 && tag == "test" {
                        steps.extend(index::steps());
                    }
                    steps.push(step);
                }
            } else {
                steps.push(spec[3].clone());
            }
            state |= set;
        }
        if actions.contains(&24)
            && (actions.last() != Some(&13)
                || !actions.contains(&28)
                || actions.contains(&12) != actions.contains(&27))
        {
            return Err((35, i));
        }
        let edges: Vec<_> = (0..i).filter(|j| mask & (1 << j) != 0).collect();
        let name = format!("z{i}");
        let mut needs = vec!["host".to_owned()];
        needs.extend(edges.iter().map(|i| format!("z{i}")));
        steps.insert(
            0,
            json!({"id":"acquired","run":"echo ready=1 >> \"$GITHUB_OUTPUT\""}),
        );
        let mut job = json!({
            "needs":needs,
            "runs-on":"${{ needs.host.outputs.runner == 'macos-15' && 'macos-15' || 'ubuntu-24.04-arm' }}",
            "outputs":{"ready":"${{ steps.acquired.outputs.ready }}"},
            "timeout-minutes":minutes,
            "steps":steps
        });
        jobs.insert(name.clone(), job.clone());
        job["runs-on"] = json!("ubuntu-24.04-arm");
        job["needs"] = json!(["host", name]);
        job["if"] = json!(format!(
            "needs.host.outputs.runner == 'macos-15' && !cancelled() && inputs.runner != 'macos-15' && (needs.{name}.result == 'cancelled' || needs.{name}.result == 'failure') && needs.{name}.outputs.ready != '1'"
        ));
        jobs.insert(format!("l{i}"), job);
        dag.push(json!([i, edges, minutes, actions, state, code]));
    }
    jobs.insert(
        "host".into(),
        json!({
            "runs-on":"ubuntu-24.04-arm",
            "timeout-minutes":3,
            "permissions":{"contents":"read","actions":"read"},
            "outputs":{"runner":"${{ steps.route.outputs.host }}"},
            "steps":[ops()[0][3],{
                "id":"route","run":"sh ci/route.sh",
                "env":{"GH_TOKEN":"${{ github.token }}","ZYME_HOST":"${{ inputs.runner || 'auto' }}"}
            }]
        }),
    );
    let mut workflow = json!({
        "name":"z5",
        "on":{"push":{"branches":["main"]},"pull_request":{},"workflow_dispatch":{"inputs":{"runner":{"type":"choice","options":["auto","macos-15","ubuntu-24.04-arm"],"default":"auto","description":"arm64"},"extended":{"type":"boolean","default":false,"description":"25+26"}}}},
        "permissions":{"contents":"read"},
        "concurrency":{"group":"z5-${{ github.workflow }}-${{ github.ref }}-${{ inputs.runner || 'auto' }}-${{ inputs.extended && 'extended' || 'regular' }}","cancel-in-progress":true},
        "env":{"ZYME":"target/release/wtn-zyme","WTN":"../wtn/target/release/wtn","CARGO_TERM_COLOR":"never","RUSTFLAGS":"-Ctarget-cpu=native","HOMEBREW_NO_INSTALL_CLEANUP":"1","CARGO_PROFILE_DEV_DEBUG":"0","CARGO_PROFILE_TEST_DEBUG":"0","CARGO_INCREMENTAL":"0"},
        "jobs":jobs
    });
    if checks {
        workflow["jobs"]["host"]["outputs"]["verified"] =
            json!("${{ steps.route.outputs.verified }}");
        for j in ["z0", "l0"] {
            workflow["jobs"][j]["env"]["ZYME_VERIFIED"] =
                json!("${{ needs.host.outputs.verified }}");
        }
        original::wire(&mut workflow)?;
        original::expand(&mut workflow)?;
        workflow["name"] = json!("z7");
        workflow["on"] = json!({"push":{"branches":["native/check"]}});
        workflow["concurrency"]["group"] = json!("z7-${{ github.ref }}");
    } else if profile == Some(true) {
        workflow["name"] = json!("z6");
        workflow["on"] = json!({"push":{"branches":["native/arm64"]}});
        workflow["env"]["ZYME_EVIDENCE"] = json!("target/release/examples/evidence");
        workflow["concurrency"]["group"] = json!("z6-${{ github.ref }}");
    }
    Ok(json!([30, dag, hash(&workflow), workflow]))
}

pub(super) fn main_flow(src: &Value, params: &Value) -> R<Value> {
    let bank = crate::library::Bank::default();
    let spec = &ops()[32][3];
    if src != &json!(bank.product(&spec["job"])?.src) || params != &json!([]) {
        return Err((35, 0));
    }
    let mut out = emit(src, params, false)?;
    place::verify(&out[1], &spec["placement"])?;
    let check = emit(&json!(bank.product(&spec["checks"])?.src), params, true)?;
    let workflow = &mut out[3];
    workflow["name"] = json!("z12");
    workflow["on"] = json!({"push":{"branches":["main"]},"pull_request":{},"workflow_dispatch":{"inputs":{"runner":{"type":"choice","options":["auto","macos-15","ubuntu-24.04-arm"],"default":"auto","description":"arm64"}}}});
    workflow["concurrency"]["group"] =
        json!("z12-${{ github.ref }}-${{ inputs.runner || 'ubuntu-24.04-arm' }}");
    workflow["jobs"]["host"]["steps"][1]["env"]["ZYME_HOST"] =
        json!("${{ inputs.runner || 'ubuntu-24.04-arm' }}");
    for job in ["z0", "l0"] {
        let steps = workflow["jobs"][job]["steps"]
            .as_array_mut()
            .ok_or((35, 0))?;
        let at = steps
            .iter()
            .position(|s| s["name"] == "test")
            .ok_or((35, 0))?;
        let source = array(&check[3]["jobs"][job]["steps"], 0)?;
        let phases = source
            .windows(5 + original::STAGES.len())
            .find(|chunk| {
                chunk[0]["name"] == "index.slot"
                    && chunk[1]["name"] == "index.restore"
                    && chunk[2]["name"] == "test"
                    && chunk[chunk.len() - 2]["name"] == "relations"
                    && chunk[chunk.len() - 1]["name"] == "replay"
            })
            .ok_or((35, 0))?;
        steps.splice(at..=at, phases.iter().cloned());
    }
    original::wire(&mut out[3])?;
    out[2] = json!(hash(&out[3]));
    Ok(out)
}
