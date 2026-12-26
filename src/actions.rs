use crate::{
    R, compile,
    library::{array, hash},
};
use serde_json::{Value, json};
use std::sync::OnceLock;

pub(crate) mod cost;

pub(super) fn ops() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../ci/ops.json")).unwrap())
}

pub(super) fn emit(src: &Value, params: &Value) -> R<Value> {
    let src = crate::session::bytes(src)?;
    let p = compile(&src)?;
    if p.effects() != 2
        || p.graph.roots.len() > 8
        || p.graph.roots.iter().any(|r| !matches!(r[0], 1 | 3))
    {
        return Err((26, 0));
    }
    let values = crate::session::numbers(params, p.arity())?;
    let mut jobs = serde_json::Map::new();
    let mut dag = vec![];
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
                    let cmd = if id == 3 && tag == "release" && !actions.contains(&7) {
                        "cargo build --release --locked --bin wtn-zyme"
                    } else {
                        cmd
                    };
                    let key = id * 32 + j as u64;
                    let mut step = json!({"name":tag,"env":{"ZYME_PHASE":cmd},"run":format!("sh ci/observe.sh {key} {tag}")});
                    if spec[3]["extended"] == true {
                        step["if"] =
                            json!("github.event_name == 'workflow_dispatch' && inputs.extended");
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
        let mut job = json!({"runs-on":"macos-15","timeout-minutes":minutes,"steps":steps});
        if !edges.is_empty() {
            job["needs"] = json!(edges.iter().map(|i| format!("z{i}")).collect::<Vec<_>>());
        }
        jobs.insert(format!("z{i}"), job);
        dag.push(json!([i, edges, minutes, actions, state, code]));
    }
    let workflow = json!({
        "name":"z5",
        "on":{"push":{"branches":["main"]},"pull_request":{},"workflow_dispatch":{"inputs":{"extended":{"type":"boolean","default":false,"description":"25+26"}}}},
        "permissions":{"contents":"read"},
        "concurrency":{"group":"z5-${{ github.workflow }}-${{ github.ref }}-${{ inputs.extended && 'extended' || 'regular' }}","cancel-in-progress":true},
        "env":{"ZYME":"target/release/wtn-zyme","WTN":"../wtn/target/release/wtn","CARGO_TERM_COLOR":"never","RUSTFLAGS":"-Ctarget-cpu=native","HOMEBREW_NO_INSTALL_CLEANUP":"1","CARGO_PROFILE_DEV_DEBUG":"0","CARGO_PROFILE_TEST_DEBUG":"0","CARGO_INCREMENTAL":"0"},
        "jobs":jobs
    });
    Ok(json!([30, dag, hash(&workflow), workflow]))
}
