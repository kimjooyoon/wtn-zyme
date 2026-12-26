use crate::{
    R, compile,
    library::{array, hash},
};
use serde_json::{Value, json};
use std::sync::OnceLock;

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
            steps.push(spec[3].clone());
            state |= set;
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
        "on":{"push":{"branches":["main"]},"pull_request":{},"workflow_dispatch":{}},
        "permissions":{"contents":"read"},
        "concurrency":{"group":"z5-${{ github.workflow }}-${{ github.ref }}","cancel-in-progress":true},
        "env":{"ZYME":"target/release/wtn-zyme","WTN":"../wtn/target/release/wtn","CARGO_TERM_COLOR":"never","RUSTFLAGS":"-Ctarget-cpu=native","HOMEBREW_NO_INSTALL_CLEANUP":"1"},
        "jobs":jobs
    });
    Ok(json!([30, dag, hash(&workflow), workflow]))
}
