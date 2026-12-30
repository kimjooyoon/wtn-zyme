use super::*;

fn fixture() -> Graph {
    let mut g = Graph {
        epoch: "a".repeat(64),
        ..Graph::default()
    };
    let file = "wtn-zyme/tests/test.rs";
    g.data.files.insert(file.into());
    let c = catalog();
    for id in &c.order {
        g.data.link(id, "test", file);
        g.inventory.live.insert(id.clone(), "fixture".into());
        let l = &c.items[id];
        for dep in c.specs[l.family]["needs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .chain(super::super::intent::intents()[l.family].reference)
        {
            g.inventory.live.insert(dep.into(), "fixture".into());
        }
        g.trials.insert(
            id.clone(),
            json!({
                "before":[1,100,50,50,0],"after":[1,10,43,46,0],"hold":"inconclusive"
            }),
        );
    }
    g
}

const BODY: Key = "wtn-zyme#delivery_octets.reply_mode_negotiation";
const READ: Key = "wtn-zyme#evidence_recheck.evidence_subject_lookup";
const NEXT: Key = "wtn-zyme#evidence_recheck.exact_proof_shortcut";
const USE: Key = "wtn-zyme#consumption_check.payment_fact_projection";

#[test]
fn optimistic_envelopes_bound_all_declarations_and_include_unknowns_only_as_possible() {
    for id in &catalog().order {
        for before in [[0, 0, 0], [1, 100, 0], [3, 4097, 1], [u64::MAX; 3]] {
            for after in [
                [0, 0, 0],
                [1, 1, 0],
                [1, 100, 0],
                [2, 4096, 0],
                [u64::MAX; 3],
            ] {
                let k = level(id, (before, after));
                assert_eq!(k == 0, screen::reject(id, before, after).is_none());
                for cost in [
                    [0, 0, 0],
                    [0, 96, 0],
                    [1, 97, 0],
                    [2, 0, 0],
                    [3, 4096, 0],
                    [3, 4097, 1],
                ] {
                    if screen::reject(id, before, cost).is_none() {
                        assert!(k <= if cost[0] == after[0] { 1 } else { 2 });
                    }
                }
            }
        }
    }
    let g = Graph::default();
    let s = summary(&g).unwrap();
    assert_eq!(s["selected"], s["unknown"]);
    assert_eq!(s["upper"], json!([0, 0, 0]));
    let mut live = fixture();
    live.trials.clear();
    let s = summary(&live).unwrap();
    assert_eq!(s["unknown"], s["selected"]);
    assert_eq!(s["upper"], json!(vec![s["selected"].clone(); 3]));
    live.trials
        .insert(READ.into(), json!({"after":[1,0,0,0,0]}));
    assert!(summary(&live).is_none());
}

#[test]
fn plan_unions_ancestors_and_a_missing_witness_blocks_only_its_dependents() {
    let mut g = fixture();
    let b = Batch::load(&g).unwrap();
    let pos = |s: &str| b.position(&json!(s)).unwrap();
    assert_eq!(b.closed[pos(BODY)], 0);
    assert_eq!(b.closed[pos(READ)], 2);
    assert_eq!(b.closed[pos(USE)], 3);
    let x = b.plan(&[json!(READ), json!(NEXT), json!(NEXT)]).unwrap();
    assert_eq!(x[0], json!(["roots", 2, "unique", 2, "retime_blocked", 2]));
    assert_eq!(x[2][3][1][1], READ);
    assert_eq!(x[3][3][1][1], NEXT);
    g.trials.get_mut(NEXT).unwrap()["after"][0] = json!(0);
    let with = Batch::load(&g).unwrap();
    assert_eq!(with.tasks[pos(NEXT)].level, 0);
    assert_eq!(with.closed[pos(NEXT)], 2);
    g.inventory.verified.insert(READ.into());
    let after = Batch::load(&g).unwrap();
    assert!(after.position(&json!(READ)).is_none());
    assert_eq!(after.closed[after.position(&json!(NEXT)).unwrap()], 0);
    g.inventory.verified.clear();
    g.data.edges.retain(|(id, _, _)| id != READ);
    let changed = Batch::load(&g).unwrap();
    assert_eq!(changed.closed[pos(NEXT)], 4);
    assert_eq!(changed.closed[pos(BODY)], 0);
    assert!(changed.tasks[pos(READ)].missing.contains(&("test", READ)));
}

#[test]
fn prerequisite_nodes_match_formal_admission_including_absent_live_families() {
    let c = catalog();
    for mask in [0_u8, 1, 3, 7, 15, 31, 63, 127, 255] {
        let live = |s: &str| s.bytes().fold(0, u8::wrapping_add) & mask != 0;
        let done = |s: &str| s.len() % 5 != 3;
        for id in &c.order {
            let l = &c.items[id];
            let old = l.after.as_ref().is_none_or(|a| done(a))
                && c.specs[l.family]["needs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .all(|d| live(d) || status::family_done(d, done))
                && super::super::intent::intents()[l.family]
                    .reference
                    .iter()
                    .all(|r| live(r));
            let mut now = true;
            status::prerequisites(id, live, |need| {
                now &= matches!(need,Need::Done(k) if done(k))
            });
            assert_eq!(old, now, "{mask} {id}");
        }
    }
}

#[test]
fn fixed_pareto_frontiers_preserve_incomparable_offers_and_never_promote() {
    let mut g = fixture();
    let b = Batch::load(&g).unwrap();
    let r = b.tasks[b.position(&json!(READ)).unwrap()].rank;
    let view = summary(&g);
    let key = json!([
        "admission",
        "try",
        b.pin,
        [
            [READ, [0, 90, 0]],
            [r, [0, 20, 0]],
            [READ, [0, 20, 0]],
            [READ, [1, 0, 0]],
            [NEXT, [0, 20, 0]],
            [USE, [0, 0, 0]],
            [BODY, [0, 10, 0]],
            [BODY, [1, 8, 0]],
            [BODY, [0, 9, 1]],
            [BODY, [1, 97, 0]],
            [BODY, [0, 96, 0]]
        ]
    ]);
    let x = g.work_rows(&key).unwrap();
    assert_eq!(
        x[0],
        json!(["hypothetical", "dispatch", false, "promote", false])
    );
    assert_eq!(x[1][2].as_u64().unwrap(), x[1][1].as_u64().unwrap() + 2);
    assert_eq!(x[3], json!([0, r, "covered_by", 1]));
    assert_eq!(x[4], json!([1, r, "frontier", true]));
    assert_eq!(x[5], json!([2, r, "covered_by", 1]));
    assert_eq!(x[6][2], "no_benefit");
    assert_eq!(x[7][3], true);
    assert_eq!(x[8][2], "no_benefit");
    assert_eq!(x[9][2], "frontier");
    assert_eq!(x[10][2], "frontier");
    assert_eq!(x[11][2], "regression");
    assert_eq!(x[12][2], "no_benefit");
    assert_eq!(x[13][3], 6);
    assert_eq!(view, summary(&g));
    assert!(g.inventory.verified.is_empty());
    g.epoch.push('b');
    assert_eq!(g.work_rows(&key).unwrap()[0][1], "stale");
}

#[test]
fn generated_repairs_are_the_exact_downward_closure_on_every_workflow() {
    let mut families = BTreeSet::new();
    for k in &catalog().order {
        if !families.insert(catalog().items[k].family) {
            continue;
        }
        for a in [[0, 0, 0], [1, 1, 0], [2, 5, 1], [2, 5, 0], [1, 4, 0]] {
            for b in [
                [0, 0, 0],
                [1, 4, 0],
                [1, 1, 1],
                [2, 6, 0],
                [3, 5, 0],
                [4, 6, 2],
            ] {
                let options = select::ceilings(k, a, b);
                assert!(options.len() <= 2);
                for c in &options {
                    assert!(c.iter().zip(b).all(|(x, y)| *x <= y));
                    assert_eq!(screen::reject(k, a, *c), None);
                    for j in 0..3 {
                        if c[j] < b[j] {
                            let mut worse = *c;
                            worse[j] += 1;
                            assert!(screen::reject(k, a, worse).is_some());
                        }
                    }
                }
                for x in 0..=b[0] {
                    for y in 0..=b[1] {
                        for z in 0..=b[2] {
                            let cost = [x, y, z];
                            assert_eq!(
                                screen::reject(k, a, cost).is_none(),
                                options
                                    .iter()
                                    .any(|o| o.iter().zip(cost).all(|(r, s)| s <= *r))
                            );
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        select::ceilings(BODY, [1, 25576, 0], [1, 24924, 0]),
        vec![[1, 24808, 0]]
    );
    let mut g = fixture();
    g.trials.get_mut(BODY).unwrap()["after"][1] = json!(97);
    let rows = g.work_rows(&json!(["admission", "repair"])).unwrap();
    let offers = rows
        .iter()
        .filter(|r| r[0] == "offer")
        .map(|r| &r[1])
        .collect::<Vec<_>>();
    let ans = g
        .work_rows(&json!(["admission", "try", rows[0][1], offers]))
        .unwrap();
    assert!(ans[1][2].as_u64().unwrap() > ans[1][1].as_u64().unwrap());
    assert!(ans.iter().skip(3).all(|r| r[2] == "frontier"));
    assert_eq!(ans[0][4], false);
}

#[test]
fn paged_plan_has_no_unbound_targets_or_cursor_reuse() {
    let mut g = fixture();
    let b = Batch::load(&g).unwrap();
    let ranks = b.tasks.iter().map(|t| t.rank).collect::<Vec<_>>();
    for key in [
        json!("admission"),
        json!(["admission", "plan", b.pin, ranks]),
        json!(["admission", READ]),
    ] {
        let mut q = json!(["work", key, 256]);
        let mut out = vec![];
        loop {
            let page = g.ask(&q).unwrap();
            assert!(page[0].is_string(), "{page}");
            assert!(page.to_string().len() < 256);
            out.extend(page[3].as_array().unwrap().clone());
            if page[2].is_null() {
                break;
            }
            q = json!(["work", key, 256, page[2]]);
        }
        assert_eq!(out, g.work_rows(&key).unwrap());
    }
    g.trials.remove(READ);
    let key = json!(["admission", "try", b.pin, [[READ, [0, 1, 0]]]]);
    assert_eq!(g.work_rows(&key).unwrap()[3][2], "unknown_reference");
    for key in [
        json!(["admission", "plan", b.pin, []]),
        json!(["admission", "plan", b.pin, [0]]),
        json!(["admission", "try", b.pin, [[READ, [0, 1, -1]]]]),
        json!(["admission", "try", b.pin, [[READ, [0, 1]]]]),
        json!(["admission", "try", b.pin, [[READ, [0, 1, 0], null]]]),
        json!(["admission", "plan", b.pin, ["bad"]]),
        json!(["admission", "plan", b.pin, [999]]),
        json!(["admission", "plan", b.pin, vec![1; 2000]]),
    ] {
        assert!(g.work_rows(&key).is_none());
    }
    let mut q = json!(["work", "admission", 256]);
    let p = g.ask(&q).unwrap();
    q.as_array_mut().unwrap().push(p[2].clone());
    g.epoch.push('1');
    assert!(g.ask(&q).is_none());
}
