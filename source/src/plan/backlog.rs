use super::{
    Check, Group, Key, STAGES, families, hash, intent, ledger, ledger_map, performance,
    performance_map, product, product_map, system, system_map,
};
use crate::{BTreeMap, BTreeSet, Graph, Result, Value, json};
use std::sync::OnceLock;

pub struct Leaf {
    pub family: Key,
    pub stage: u64,
    pub input: Key,
    pub output: Key,
    pub probe: Key,
    pub reject: Key,
    pub check: Check,
    pub after: Option<String>,
}

impl Leaf {
    pub fn row(&self, id: &str, state: &str) -> Value {
        json!({"id":id,"state":state,"family":self.family,"input":self.input,"output":self.output,
            "probe":self.probe,"reject":self.reject,"check":self.check,"after":self.after,"stage":self.stage})
    }
}

pub struct Catalog {
    pub items: BTreeMap<String, Leaf>,
    pub specs: BTreeMap<String, Value>,
    pub anchor: String,
    pub order: Vec<String>,
}

pub fn probe(id: &str, sample: &Value) -> bool {
    ledger::validate(id, sample)
        || performance::validate(id, sample)
        || system::validate(id, sample)
        || product::validate(id, sample)
}

fn name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn groups() -> impl Iterator<Item = &'static Group> {
    product_map::ROWS
        .iter()
        .chain(ledger_map::ROWS)
        .chain(performance_map::ROWS)
        .chain(system_map::ROWS)
}

fn make() -> Result<Catalog> {
    let mut specs = BTreeMap::new();
    for row in product::specs()
        .into_iter()
        .chain(ledger::specs())
        .chain(performance::specs())
        .chain(system::specs())
    {
        let id = row["id"].as_str().ok_or("family")?.to_owned();
        if specs.insert(id.clone(), row).is_some() {
            return Err(format!("repeat:{id}").into());
        }
    }
    let mut seen = BTreeSet::new();
    let mut outputs = BTreeSet::new();
    let mut items = BTreeMap::new();
    let mut order = Vec::new();
    let mut contract = Vec::new();
    for stage in &STAGES {
        for &family in stage.features {
            let mut candidates = groups().filter(|row| row.0 == family);
            let &(_, rows) = candidates.next().ok_or_else(|| format!("group:{family}"))?;
            if rows.is_empty() || candidates.next().is_some() {
                return Err("coverage".into());
            }
            let rule = intent::intents().get(family).ok_or("intent")?;
            contract.push(json!([
                family,
                rule.goal,
                rule.decision,
                rule.gain,
                rule.reference
            ]));
            for &(key, input, output, method, reject, metric, prior) in rows {
                let id = format!("{family}.{key}");
                let after = (!prior.is_empty()).then(|| format!("{family}.{prior}"));
                if ![key, input, output].into_iter().all(name)
                    || [method, reject]
                        .iter()
                        .any(|s| s.len() < 4 || s.len() > 160 || !s.is_ascii())
                    || after.as_ref().is_some_and(|p| !items.contains_key(p))
                    || !seen.insert(method)
                    || !outputs.insert((input, output))
                    || items.contains_key(&id)
                {
                    return Err(format!("invalid:{id}").into());
                }
                let check = *stage
                    .checks
                    .iter()
                    .find(|c| c.0 == metric)
                    .ok_or_else(|| format!("metric:{id}"))?;
                let leaf = Leaf {
                    family,
                    stage: stage.id,
                    input,
                    output,
                    probe: method,
                    reject,
                    check,
                    after,
                };
                contract.push(leaf.row(&id, "planned"));
                order.push(id.clone());
                items.insert(id, leaf);
            }
        }
    }
    let digest = hash(&serde_json::to_vec(&(
        &specs,
        contract,
        super::policy(),
        super::status::contract(),
        super::workflow::contract(),
        super::pairs::schema(),
    ))?);
    let mut c = Catalog {
        items,
        specs,
        order,
        anchor: format!("contract/{digest}"),
    };
    c.order = super::workflow::sequence(&c)?;
    Ok(c)
}

fn registry() -> &'static std::result::Result<Catalog, String> {
    static TABLE: OnceLock<std::result::Result<Catalog, String>> = OnceLock::new();
    TABLE.get_or_init(|| make().map_err(|e| e.to_string()))
}

pub fn catalog() -> &'static Catalog {
    registry().as_ref().expect("catalog")
}

pub fn targets() -> BTreeSet<Key> {
    catalog().items.keys().map(String::as_str).collect()
}

pub fn validate() -> Result<()> {
    let c = registry().as_ref().map_err(|x| x.as_str())?;
    let all = families();
    if c.specs.keys().map(String::as_str).collect::<BTreeSet<_>>() != all
        || intent::intents().keys().copied().collect::<BTreeSet<_>>() != all
        || groups().count() != all.len()
    {
        return Err("plan_coverage".into());
    }
    let mut prior = BTreeSet::new();
    for stage in &STAGES {
        for &id in stage.features {
            let spec = &c.specs[id];
            for field in ["needs", "input", "output", "probe", "reject", "metrics"] {
                let list = spec[field].as_array().ok_or("spec")?;
                let mut unique = BTreeSet::new();
                for val in list {
                    let s = val.as_str().ok_or("type")?;
                    if !s.is_ascii()
                        || s.is_empty()
                        || !unique.insert(s)
                        || (field == "metrics" && !stage.checks.iter().any(|row| row.0 == s))
                        || (field == "needs" && all.contains(s) && !prior.contains(s))
                    {
                        return Err(format!("spec:{id}:{field}:{s}").into());
                    }
                }
                if list.is_empty() {
                    return Err("empty_spec".into());
                }
            }
            if !probe(id, &spec["sample"]) || probe(id, &Value::Null) {
                return Err(format!("probe:{id}").into());
            }
            prior.insert(id);
        }
    }
    Ok(())
}

impl Graph {
    pub fn plan_nodes(&mut self) {
        let data = &mut self.data;
        let all = families();
        let c = catalog();
        data.nodes.insert(c.anchor.clone());
        let endpoint = |id: &str| {
            if all.contains(id) && !self.inventory.live.contains_key(id) {
                format!("pending:{id}")
            } else {
                id.to_owned()
            }
        };
        for (&family, intent) in intent::intents() {
            let node = endpoint(family);
            let goal = format!("goal/{}", intent.goal);
            data.nodes.insert(goal.clone());
            data.link(&c.anchor, "goal", &goal);
            data.link(&goal, "decision", &node);
            for reference in intent.reference {
                data.link(&node, "compare_to", reference);
            }
            for dep in c.specs[family]["needs"].as_array().unwrap() {
                data.link(&node, "requires", &endpoint(dep.as_str().unwrap()));
            }
        }
        for stage in &STAGES {
            for (metric, _, _, _) in stage.checks {
                let m = format!("metric/{metric}");
                data.nodes.insert(m.clone());
                data.link(&m, "criterion_of", &stage.node());
            }
        }
        for (id, leaf) in &c.items {
            let state = format!("state/{}", self.inventory.state(id));
            let parent = endpoint(leaf.family);
            data.nodes.insert(id.clone());
            data.nodes.insert(state.clone());
            data.link(&parent, "design", id);
            data.link(id, "family", &parent);
            data.link(id, "state", &state);
            data.link(id, "judged_by", &format!("metric/{}", leaf.check.0));
            if let Some(prev) = &leaf.after {
                data.link(id, "needs", prev)
            }
        }
    }
}
