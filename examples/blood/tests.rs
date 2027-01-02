use super::*;

#[test]
fn no_fallback_or_root_substitution() {
    let report =
        json!({"modules":["Book"],"roots":[["Book","Book.a"],["Book","Book.b"]],"declarations":13});
    let reply = json!({"v":1,"engine":"kernel","status":"verified","checked":13,"roots":["Book.a","Book.b"],
        "axioms":["Quot.sound","Classical.choice","propext"]});
    accept(&report, &reply).unwrap();
    for (k, other) in [
        ("v", json!(2)),
        ("engine", json!("arithmetic")),
        ("status", json!("unknown")),
        ("status", json!("rejected")),
        ("checked", json!(12)),
        ("roots", json!(["Book.a"])),
        ("roots", json!(["Book.a", "Book.a"])),
        ("roots", json!(["Book.b", "Book.a"])),
        ("axioms", json!(["sorryAx"])),
        ("axioms", Value::Null),
    ] {
        let mut bad = reply.clone();
        bad[k] = other;
        assert!(accept(&report, &bad).is_err());
    }
    for (k, other) in [
        ("modules", json!(["Other"])),
        ("roots", json!([])),
        ("roots", json!([["Book", "Book.a"], ["Book", "Book.a"]])),
    ] {
        let mut bad = report.clone();
        bad[k] = other;
        assert!(roots(&bad).is_err());
    }
}

#[test]
fn unique_module_resolution_reverse_edges_and_pagination() {
    let graph = Catalog::load(None).unwrap();
    for g in graph.groups.values() {
        let order = graph.order(g).unwrap();
        assert_eq!(
            order.len(),
            order.iter().map(|p| name(p)).collect::<BTreeSet<_>>().len()
        );
        for (i, k) in order.iter().enumerate() {
            assert!(graph.imports[k].iter().all(|p| order[..i].contains(p)));
        }
    }
    assert_eq!(
        graph.find("succession/", 0).unwrap()["rows"][0][1],
        "succession"
    );
    assert!(graph.find("Book", usize::MAX).is_err());
    let a = graph.find("proof/", 0).unwrap();
    let b = graph.find("proof/", 4).unwrap();
    assert_eq!(a["next"], 4);
    assert_ne!(a["rows"][0], b["rows"][0]);
    assert!(
        graph.imports["proof/induction/bytes/ByteProof.lean"]
            .contains(&"bytes/LivePrice.lean".into())
    );
    assert_eq!(
        graph.imports["bytes/LivePrice.lean"],
        ["proof/induction/price/PriceEvidence.lean"]
    );
}
