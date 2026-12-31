use super::*;

fn sample() -> (Vec<u8>, V) {
    let mut pins = json!({});
    let mut repos = json!({});
    for i in 0..9 {
        let id = format!("r{i}");
        let sha = format!("{i:040x}");
        pins[&id] = json!(sha);
        repos[&id] = json!([sha, 1, 0, 1]);
    }
    let source = json!({"v":1,"repo":repos,"ok":true,"hold":[],"nodes":["r1#x"]})
        .to_string()
        .into_bytes();
    let mut plan = json!({"v":1,"graph":hash(&source),"repo":pins,"counts":{"targets":1,"planned":0,"in_progress":1,"done":0,"remaining":1,"total":1,"current":1},"current":["r1#x"],"targets":["r1#x"],"families":["r1#x"],"stages":[],"observed":{}});
    let mut first = Vec::new();
    for (name, op, n) in super::first() {
        first.push(json!([name, op, n, "u"]));
        plan["observed"][name] = n.into();
    }
    for id in 1..=10 {
        let checks = if id == 1 {
            first.clone()
        } else {
            (0..10)
                .map(|i| json!([format!("m{i}"), "le", 100, "us"]))
                .collect()
        };
        plan["stages"].as_array_mut().unwrap().push(json!({"id":id*10,"feature":"r1#x","features":["r1#x"],"requires":["r1#x"],"checks":checks}));
    }
    (source, plan)
}
fn rows(g: &[u8], p: &V) -> V {
    let b = bind(g, p.to_string().as_bytes(), 44, 2).unwrap().binding;
    let rows: Vec<_> = (2..=10)
        .flat_map(|n| (0..10).map(move |i| json!([10 * n, format!("m{i}"), 100, "us"])))
        .collect();
    json!({"binding":b,"rows":rows})
}
fn run(g: &[u8], p: &V, e: Option<&V>) -> Result<V> {
    evaluate(
        g,
        p.to_string().as_bytes(),
        44,
        2,
        e.map(|v| v.to_string().into_bytes()).as_deref(),
    )
}
#[test]
fn reviewed_pack_binds_the_exact_output_and_rejects_drift() {
    let (g, p) = sample();
    let plan = p.to_string();
    let e = rows(&g, &p);
    let input = json!([
        [hash(&g), 44, 2, crate::plan::catalog().anchor],
        e["rows"],
        []
    ]);
    let check = |v: &V| packed(&g, plan.as_bytes(), 44, 2, v.to_string().as_bytes());
    let (gate, bytes) = check(&input).unwrap();
    let duplicate = plan.replacen('{', "{\"v\":1,", 1);
    assert!(bind(&g, duplicate.as_bytes(), 44, 2).is_err());
    let mut duplicate = b"{\"ok\":true,".to_vec();
    duplicate.extend_from_slice(&g[1..]);
    let mut other = p.clone();
    other["graph"] = hash(&duplicate).into();
    assert!(bind(&duplicate, other.to_string().as_bytes(), 44, 2).is_err());
    assert_eq!(bytes, format!("{e}\n").as_bytes());
    assert_eq!(gate["observations"], hash(&bytes));
    assert_eq!(
        gate,
        evaluate(&g, plan.as_bytes(), 44, 2, Some(&bytes)).unwrap()
    );
    for i in 0..4 {
        let mut other = input.clone();
        other[0][i] = V::Null;
        assert!(check(&other).is_err());
    }
    for i in 0..4 {
        let mut other = input.clone();
        other[1][0][i] = V::Null;
        assert!(check(&other).is_err());
    }
    let mut other = input;
    other.as_array_mut().unwrap().push(json!({}));
    assert!(check(&other).is_err());
}

#[test]
fn exact_first_gate() {
    let (g, mut p) = sample();
    let out = run(&g, &p, None).unwrap();
    assert_eq!(out["ready_stages"], json!([10]));
    assert_eq!(out["progress"], 0);
    assert_eq!(out["run_stages"], json!([]));
    assert_eq!(out["next_check"], 20);
    for (name, op, n) in super::first() {
        if name == "repos" {
            continue;
        }
        p["observed"][name] = (if op == "ge" { n - 1 } else { n + 1 }).into();
        let out = run(&g, &p, None).unwrap();
        assert_eq!(out["readiness"], 0);
        assert_eq!(out["ready"], false);
        p["observed"][name] = n.into();
    }
}
#[test]
fn contiguous_frontier_and_regression() {
    let (g, p) = sample();
    let mut e = rows(&g, &p);
    let ok = run(&g, &p, Some(&e)).unwrap();
    assert_eq!(ok["readiness"], 100);
    assert_eq!(ok["next_check"], V::Null);
    for i in 0..90 {
        e["rows"][i][2] = 101.into();
        let out = run(&g, &p, Some(&e)).unwrap();
        assert_eq!(out["readiness"], 10 * (i / 10 + 1));
        assert_eq!(out["passed"], 99);
        e["rows"][i][2] = 100.into();
    }
    e["rows"].as_array_mut().unwrap().remove(0);
    assert_eq!(run(&g, &p, Some(&e)).unwrap()["readiness"], 10);
}
#[test]
fn subject_coverage() {
    let (g, mut p) = sample();
    p["stages"][0]["requires"] = json!(["r1#other"]);
    assert_eq!(run(&g, &p, None).unwrap()["ready"], false);
    p["stages"][0]["features"] = json!([]);
    assert!(run(&g, &p, None).is_err());
}
#[test]
fn no_replayed_or_malformed_input() {
    let (g, p) = sample();
    for (key, x) in [
        ("graph", json!("x")),
        ("plan", json!("x")),
        ("attempt", json!(1)),
        ("run", json!(45)),
        ("repo", json!({})),
    ] {
        let mut e = rows(&g, &p);
        e["binding"][key] = x;
        assert!(run(&g, &p, Some(&e)).is_err());
    }
    for bad in [
        json!([10, "m0", 0, "us"]),
        json!([20, "m0", 1, "s"]),
        json!([20, "m0", null, "us"]),
        json!([20, "other", 1, "us"]),
        json!([20, "m1", 1, "us"]),
        json!([20, "m0", -10, "us"]),
    ] {
        let mut e = rows(&g, &p);
        e["rows"][0] = bad;
        assert!(run(&g, &p, Some(&e)).is_err());
    }
    for key in [
        "repo", "current", "targets", "families", "stages", "graph", "observed", "counts",
    ] {
        let mut bad = p.clone();
        bad[key] = V::Null;
        assert!(run(&g, &bad, None).is_err());
    }
    let mut bad = p.clone();
    bad["stages"][0]["checks"][0][2] = 1.into();
    assert!(run(&g, &bad, None).is_err());
    let mut bad = p.clone();
    bad["stages"][1]["id"] = 10.into();
    assert!(run(&g, &bad, None).is_err());
    let mut bad = p.clone();
    bad["stages"][1]["checks"][1][0] = "m0".into();
    assert!(run(&g, &bad, None).is_err());
}
