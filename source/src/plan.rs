use crate::{BTreeSet, Graph, Result, Value, hash, json, replay};
use std::path::Path;

pub(crate) mod admission;
mod backlog;
mod batch;
mod benefit;
mod find;
pub(crate) mod fixtures;
mod intent;
pub(crate) fn references(family: &str) -> [&'static str; 2] {
    intent::intents()[family].reference
}
mod ledger;
mod ledger_map;
mod observe;
mod origin;
mod preview;
pub(crate) mod screen;
pub use origin::origin;
mod pairs;
pub use pairs::reduce;
mod performance;
mod performance_map;
mod product;
mod product_map;
#[cfg(test)]
mod rollout_tests;
mod search;
mod status;
pub(crate) const MIN_PAIRS: usize = 31;
pub(crate) const MAX_SPREAD_BP: u64 = 300;
mod trials;
pub(crate) use trials::{Trial, assessed, bind_trials};
mod system;
mod system_map;
mod work;
mod workflow;
pub use backlog::{catalog, targets};
pub(crate) use status::comparison;
pub use status::{assess, family_done};
type Key = &'static str;
type Group = (Key, &'static [(Key, Key, Key, Key, Key, Key, Key)]);
mod stages;
pub use stages::STAGES;

type Check = (&'static str, &'static str, u64, &'static str);

pub struct Stage {
    pub id: u64,
    pub features: &'static [&'static str],
    pub requires: &'static [&'static str],
    pub method: &'static str,
    pub checks: [Check; 10],
}

impl Stage {
    pub fn node(&self) -> String {
        format!("plan/{}", self.id)
    }

    pub fn report(&self) -> Value {
        json!({"id":self.id,"feature":self.features[0],"features":self.features,
            "requires":self.requires,"after":self.id-10,"method":self.method,"checks":self.checks})
    }
}

pub fn policy() -> Vec<Value> {
    STAGES.iter().map(Stage::report).collect()
}

pub fn families() -> BTreeSet<&'static str> {
    STAGES
        .iter()
        .flat_map(|s| s.features.iter().copied())
        .collect()
}

pub fn validate() -> Result<()> {
    let mut prior = BTreeSet::new();
    let all = families();
    let mut metrics = BTreeSet::new();
    for (index, stage) in STAGES.iter().enumerate() {
        if stage.id != (index as u64 + 1) * 10
            || stage.features.is_empty()
            || stage.method.is_empty()
            || stage.requires.is_empty()
            || stage
                .requires
                .iter()
                .any(|id| all.contains(id) && !prior.contains(id))
        {
            return Err("stage".into());
        }
        for &id in stage.features {
            if !id.starts_with("wtn-zyme#") || !prior.insert(id) {
                return Err("feature".into());
            }
        }
        for (key, op, _, unit) in stage.checks {
            if !metrics.insert(key) || !matches!(op, "eq" | "ge" | "le") || unit.is_empty() {
                return Err("check".into());
            }
        }
    }
    backlog::validate()
}

fn load(args: &mut impl Iterator<Item = String>) -> Result<Graph> {
    let path = args.next().ok_or("graph")?;
    let pin = args.next().ok_or("pin")?;
    let g = replay::load(Path::new(&path), &pin)?;
    if !g.data.nodes.contains("plan/10") {
        return Err("missing_inventory".into());
    }
    Ok(g)
}

pub fn run(mode: &str, mut args: impl Iterator<Item = String>) -> Result<bool> {
    validate()?;
    let graph = load(&mut args)?;
    if mode == "9" {
        let next = load(&mut args)?;
        if args.next().is_some() {
            return Err("args".into());
        }
        println!("{}", graph.delta(&next));
        return Ok(true);
    }
    if args.next().is_some() {
        return Err("args".into());
    }
    if !graph.data.nodes.contains(&catalog().anchor) {
        return Err("contract_mismatch".into());
    }
    let mut output = graph.plan();
    let metrics = observe::measure(&graph)?;
    let passed = STAGES[0].checks.iter().all(|(name, op, limit, _)| {
        metrics
            .get(name)
            .and_then(Value::as_u64)
            .is_some_and(|n| match *op {
                "eq" => n == *limit,
                "le" => n <= *limit,
                "ge" => n >= *limit,
                _ => false,
            })
    });
    output["observed"] = metrics;
    output["ready"] = json!(if passed { 10 } else { 0 });
    println!("{output}");
    Ok(passed)
}

impl Graph {
    fn delta(&self, next: &Graph) -> Value {
        let old = &self.inventory.live;
        let new = &next.inventory.live;
        let changes = |a: &crate::BTreeMap<String, String>, b: &crate::BTreeMap<String, String>| {
            a.keys()
                .filter(|id| !b.contains_key(*id))
                .cloned()
                .collect::<Vec<_>>()
        };
        let retyped = old
            .iter()
            .filter_map(|(id, k)| new.get(id).filter(|n| *n != k).map(|n| json!([id, k, n])))
            .collect::<Vec<_>>();
        json!({"v":1,"graph":[self.epoch,next.epoch],"counts":[old.len(),new.len()],
            "added":changes(new,old),"removed":changes(old,new),"retyped":retyped})
    }

    pub fn plan(&self) -> Value {
        let policy = policy();
        let digest = hash(&serde_json::to_vec(&policy).unwrap());
        let current = self.inventory.live.keys().collect::<Vec<_>>();
        let pending = targets()
            .into_iter()
            .filter(|k| !self.inventory.live.contains_key(*k))
            .collect::<Vec<_>>();
        json!({"v":1,"graph":self.epoch,"repo":self.repos,"policy":digest,"counts":self.inventory.counts(),
            "current":current,"historical":self.inventory.historical,"targets":targets(),"pending":pending,
            "families":families(),"contract":catalog().anchor,"spec":catalog().specs,
            "backlog":self.inventory.backlog(),"decision":intent::intents().iter().map(|(id,i)|json!([id,i.goal,i.decision,i.gain,i.reference])).collect::<Vec<_>>(),
            "completion":status::contract(),"samples":pairs::schema(),"workflows":workflow::contract(),"sequence":catalog().order,
            "by_repo":self.inventory.totals(),"stages":policy,
            "safety":{"write":false,"publish":false,"sign":false,"grant":false,"retry":false},
            "sampling":{"pair":"same_revision_fixture_output_scope_cpu_cache","clock":"monotonic_ns",
                "rss":"process_peak_bytes","profile":"release","samples_min":31,"warmup":3,
                "max_relative_error_bp":300,"inconclusive":"hold","reference":"WTN",
                "ratio_scale":1000,"tails":["p50","p95","p99"],"workload":"synthetic_only"}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_and_deltas_follow_source_ids_not_edges_or_pending_nodes() {
        validate().unwrap();
        let mut a = crate::tests::workspace();
        a.connect().unwrap();
        let n = targets().len();
        assert_eq!(a.inventory.counts()["total"], n + 2);
        let mut b = crate::tests::workspace();
        b.connect().unwrap();
        let id = catalog()
            .items
            .iter()
            .find(|(_, l)| l.stage == 20)
            .unwrap()
            .0
            .as_str();
        b.inventory.live.insert(id.into(), "wire".into());
        b.inventory.live.remove("wtn#app");
        let counts = b.inventory.counts();
        assert_eq!(counts["planned"], n - 1);
        assert_eq!(counts["in_progress"], 1);
        assert_eq!(counts["total"], n + 1);
        assert_eq!(a.delta(&b)["added"], json!([id]));
        assert_eq!(a.delta(&b)["removed"], json!(["wtn#app"]));
        assert_eq!(b.ask(&json!(["plan"])).unwrap()[3][1][2], 1);
        assert_eq!(
            b.ask(&json!(["features", id])).unwrap()[3],
            json!([[id, "wire", 20]])
        );
        assert!(b.ask(&json!(["stage", 11])).is_none());
        assert_eq!(b.ask(&json!(["stage", 30, 4096])).unwrap()[2], Value::Null);
    }
}
