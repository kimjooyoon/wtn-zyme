use super::{assess, catalog, families, intent::intents, pairs, reduce};
use crate::{BTreeSet, Graph, Value, json};

fn fixtures() -> (Value, Value, Vec<Value>) {
    let c = catalog();
    let path = "wtn-zyme/tests/paired.rs";
    let mut graph = json!({"edges":[],"files":{(path):[1,1,"c".repeat(40)]}});
    let mut ids = BTreeSet::new();
    let mut rows = Vec::new();
    let groups = families();
    for id in &c.order {
        let leaf = &c.items[id];
        graph["edges"]
            .as_array_mut()
            .unwrap()
            .push(json!([id, "checked_by", path]));
        ids.insert(id.as_str());
        ids.extend(intents()[leaf.family].reference);
        for need in c.specs[leaf.family]["needs"].as_array().unwrap() {
            let dep = need.as_str().unwrap();
            if !groups.contains(dep) || super::STAGES[0].features.contains(&dep) {
                ids.insert(dep);
            }
        }
        let batch = pairs::sample(id, path);
        rows.push(reduce(&json!([batch])).unwrap()[0].take());
    }
    (json!({"current":ids}), graph, rows)
}

#[test]
fn simulated_evidence_drives_every_boundary_without_requiring_future_parent_stubs() {
    let (plan, graph, rows) = fixtures();
    let n = rows.len();
    for k in 1..=10 {
        let cut = (n * k).div_ceil(10);
        for count in [cut - 1, cut] {
            let out = assess(&plan, &graph, Some(&json!(&rows[..count]))).unwrap();
            assert_eq!(out["rejected"], json!({}));
            assert_eq!(out["verified"].as_array().unwrap().len(), count);
            assert_eq!(
                out["states"],
                json!({"planned":0,"in_progress":n-count,"done":count})
            );
            assert_eq!(out["progress"], 10 * (k - usize::from(count < cut)));
            assert_eq!(out["run_stages"].as_array().unwrap().len(), count * 10 / n);
        }
    }
}

#[test]
fn stale_parent_evidence_blocks_consumers_and_receipt_cursors_do_not_cross_epochs() {
    let (plan, graph, mut rows) = fixtures();
    let id = "wtn-zyme#evidence_recheck.evidence_subject_lookup";
    let consumer = "wtn-zyme#consumption_check.payment_fact_projection";
    rows.retain(|r| r[0] != id);
    let out = assess(&plan, &graph, Some(&json!(rows))).unwrap();
    assert_eq!(out["rejected"][consumer], "dependency");
    let mut g = Graph::default();
    let page = g.ask(&json!(["checkpoint", 10, 320])).unwrap();
    g.epoch = "different".into();
    assert!(g.ask(&json!(["checkpoint", 10, 320, page[2]])).is_none());
}

#[test]
fn every_planned_action_has_a_bounded_exact_query_and_no_synthetic_promotion() {
    let mut g = Graph::default();
    for id in &catalog().order {
        for op in ["feature", "why"] {
            let x = g.ask(&json!([op, id, 512])).unwrap();
            assert_eq!(x[3][0][0], id.as_str());
            assert_eq!(x[3][0][1], "planned");
            assert!(x.to_string().len() < 512);
        }
    }
    for family in families() {
        let sample = g.ask(&json!(["example", family, 4096])).unwrap();
        assert!(sample[2].is_null());
        let x = g.ask(&json!(["probe", [family, sample[3][0][2]]])).unwrap();
        assert_eq!(
            x[3][0],
            json!({"synthetic":true,"accepted":true,"promote":false})
        );
    }
    assert_eq!(g.inventory.counts()["done"], 0);
    g.inventory
        .live
        .insert(catalog().order[0].clone(), "wire".into());
    assert_eq!(g.inventory.counts()["in_progress"], 1);
    assert_eq!(g.inventory.counts()["done"], 0);
}

#[test]
fn incomplete_unrelated_domains_do_not_schedule_future_checks() {
    let (p, g, rows) = fixtures();
    let c = catalog();
    for n in [0, 1, 54, 55, 108, 109, 150, 274, rows.len()] {
        let out = assess(&p, &g, Some(&json!(&rows[..n]))).unwrap();
        let expected: Vec<_> = super::STAGES
            .iter()
            .filter(|stage| {
                stage.id == 10 || c.order[n..].iter().all(|id| c.items[id].stage != stage.id)
            })
            .map(|s| s.id)
            .collect();
        assert_eq!(out["domains_due"], json!(expected));
        assert_eq!(out["effects"].as_object().unwrap().len(), n);
    }
    let n = c.items.len().div_ceil(10);
    let mut bad = rows[..n].to_vec();
    bad[0][6] = json!([3, 512, 100, 4096, 0]);
    bad[0][7] = json!([3, 512, 50, 4096, 0]);
    let verdict = assess(&p, &g, Some(&json!(bad))).unwrap();
    assert_eq!(verdict["rejected"][&c.order[0]], "no_benefit");
    assert_eq!(verdict["progress"], 0);
}

#[test]
fn discovery_from_agent_terms_fits_one_budget() {
    let g = Graph::default();
    let api = g.ask(&json!(["api"])).unwrap();
    assert!(api[3].as_array().unwrap().iter().any(|x| x[0] == "lookup"));
    assert!(!api[2].is_null());
    assert_eq!(
        g.ask(&json!(["api", null, 768, api[2]])).unwrap(),
        g.ask(&json!(["api", "", 768, api[2]])).unwrap()
    );
    assert!(g.ask(&json!(["lookup", null])).is_none());
    for (term, id) in [
        ("dependency", "wtn-zyme#incremental_image.impact_preview"),
        ("pattern", "wtn-zyme#bounded_generation.rewrite_batch"),
        (
            "uncertain",
            "wtn-zyme#recovery_step.uncertain_action_filter",
        ),
    ] {
        let page = g.ask(&json!(["lookup", term])).unwrap();
        assert!(
            page[3].as_array().unwrap().iter().any(|r| r[1] == id),
            "{term}"
        );
        let mut bytes = api.to_string().len() + page.to_string().len() + 2;
        for op in ["feature", "worth", "next"] {
            let ans = g.ask(&json!([op, id])).unwrap();
            assert!(ans[2].is_null());
            bytes += ans.to_string().len() + 1;
        }
        assert!(bytes <= 5120);
    }
}
