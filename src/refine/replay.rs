use super::*;

struct Prefix {
    start: Value,
    checkpoints: Vec<Value>,
    steps: Vec<Value>,
}

impl Prefix {
    fn build(base: &Value, commands: &Value) -> Option<Self> {
        let mut state = triple(base)?;
        let mut seal = hash(&json!(["zyme.refine", 1, state]));
        let start = json!([0, state, seal]);
        let mut checkpoints = vec![start.clone()];
        let mut steps = Vec::new();
        for (index, item) in list(commands, LIMIT)?.iter().enumerate() {
            let cmd = event(item)?;
            let outcome = step(state, cmd);
            let accepted = outcome.is_ok();
            state = outcome.unwrap_or(state);
            steps.push(json!([index + 1, seal, accepted, state]));
            seal = hash(&json!([seal, cmd, accepted, state]));
            checkpoints.push(json!([index + 1, state, seal]));
        }
        Some(Self {
            start,
            checkpoints,
            steps,
        })
    }
}

fn validate(v: &Value) -> Option<usize> {
    let [index, state, seal] = row(v)?;
    let index = nat(index)? as usize;
    triple(state)?;
    hex(seal, 64)?;
    (index <= LIMIT).then_some(index)
}

pub(super) fn checkpoint(base: &Value, commands: &Value, choices: &Value) -> Option<Value> {
    let prefix = Prefix::build(base, commands)?;
    let mut best = 0;
    for candidate in list(choices, LIMIT)? {
        let index = validate(candidate)?;
        if prefix.checkpoints.get(index) == Some(candidate) {
            best = best.max(index);
        }
    }
    Some(json!([
        prefix.checkpoints[best],
        &list(commands, LIMIT)?[best..],
        prefix.checkpoints.last()?
    ]))
}

pub(super) fn induct(
    base: &Value,
    commands: &Value,
    start: &Value,
    old: &Value,
    more: &Value,
) -> Option<Value> {
    let prefix = Prefix::build(base, commands)?;
    let mut witnesses = BTreeMap::new();
    let retained = list(old, LIMIT)?;
    for (i, item) in retained.iter().chain(list(more, LIMIT)?).enumerate() {
        let [number, seal, accepted, state] = row(item)?;
        let n = id(number)? as usize;
        hex(seal, 64)?;
        accepted.as_bool()?;
        triple(state)?;
        if n > prefix.steps.len()
            || (i < retained.len() && n != i + 1)
            || witnesses.insert(n, item).is_some()
        {
            return None;
        }
    }
    if start.is_null() {
        return Some(json!(["missing", null, "base"]));
    }
    validate(start)?;
    if prefix.start != *start {
        return Some(json!(["counterexample", null, "base"]));
    }
    for (i, required) in prefix.steps.iter().enumerate() {
        let status = match witnesses.get(&(i + 1)) {
            Some(&w) if w == required => continue,
            Some(_) => "counterexample",
            None => "missing",
        };
        return Some(json!([status, prefix.checkpoints[i], i + 1]));
    }
    Some(json!(["covered", prefix.checkpoints.last()?, null]))
}
