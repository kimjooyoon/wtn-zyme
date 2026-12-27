use super::*;

fn fixture(family: &str, bound: bool, bytes: [u64; 3]) -> Value {
    let [a, b, c] = bytes;
    let id = super::super::ids(true, true, false, false)
        .find(|id| id.starts_with(family))
        .unwrap();
    let spec = json!([
        id,
        "op",
        805,
        [1, usize::from(bound), 0],
        1,
        [a, b, 80],
        ["a", "b", "answer"],
        0
    ]);
    let res = json!([
        id,
        805,
        [0, 0, 1],
        [a.min(b), c, 80],
        ["old", "c", "answer"],
        10
    ]);
    let r = pick(&spec, &res).unwrap();
    let samples = if r[1].is_null() {
        json!(
            (0..PAIRS)
                .map(|i| [i, i % 2, 100, 300, 80, 270])
                .collect::<Vec<_>>()
        )
    } else {
        json!([[0, 0, 100, 300, 80, 270]])
    };
    json!([
        null,
        null,
        [[spec, samples]],
        null,
        [null, [res]],
        null,
        null,
        [hash(PROOF.1), [r]]
    ])
}

fn run(v: &Value) -> Result<()> {
    verify(v, v[2].as_array().unwrap())
}

#[test]
fn frame_is_chosen_before_observing_costs_and_follows_declared_benefit() -> Result<()> {
    for (task, bound, sizes, mode, why, prior) in [
        (
            "delivery_octets",
            true,
            [100, 97, 96],
            110,
            None,
            Some("no_benefit"),
        ),
        ("delivery_octets", true, [100, 96, 96], 106, None, None),
        (
            "delivery_octets",
            true,
            [100, 100, 98],
            110,
            Some("no_benefit"),
            Some("no_benefit"),
        ),
        ("delivery_octets", true, [4097, 4096, 4096], 106, None, None),
        (
            "delivery_octets",
            false,
            [4097, 4096, 1],
            110,
            Some("compiler_only"),
            Some("compiler_only"),
        ),
        (
            "evidence_recheck",
            true,
            [200, 40, 2],
            110,
            Some("no_benefit"),
            Some("no_benefit"),
        ),
        (
            "consumption_check",
            true,
            [200, 40, 2],
            110,
            Some("no_benefit"),
            Some("no_benefit"),
        ),
    ] {
        let v = fixture(&format!("wtn-zyme#{task}"), bound, sizes);
        run(&v)?;
        let r = &v[7][1][0];
        assert_eq!(r[0], mode);
        assert_eq!(r[1], json!(why));
        assert_eq!(r[2], json!(prior));
        let s = spec(&v, 0);
        assert_eq!(s[5][1], sizes[2]);
        assert_eq!(s[6][1], if mode == 110 { "c" } else { "b" });
        assert_eq!(s[6][2], "answer");
        let summary = summary(&v[7])?;
        assert_eq!(summary["pairs"], if why.is_some() { 0 } else { 31 });
        assert_eq!(summary["promote"], false);
    }
    Ok(())
}

#[test]
fn no_missing_pair_extra_arm_or_fabricated_exemption() {
    let yes = fixture("wtn-zyme#delivery_octets", true, [100, 99, 50]);
    let no = fixture("wtn-zyme#consumption_check", true, [100, 99, 50]);
    for (base, ptr, value) in [
        (&yes, "/2/0/1", Value::Null),
        (&yes, "/2/0/1/0/3", json!(0)),
        (&yes, "/7/1/0/1", json!("no_benefit")),
        (&yes, "/7/1/0/0", json!(106)),
        (&yes, "/7/0", json!("wrong")),
        (&yes, "/7/1", json!([])),
        (&yes, "/4/1/0/4/2", json!("bad")),
        (&no, "/2/0/1", yes[2][0][1].clone()),
        (&no, "/2/0/1", json!([])),
        (&no, "/2/0/1/0/1", json!(1)),
        (&no, "/2/0/1/0/4", json!(0)),
        (&no, "/7/1/0/1", Value::Null),
        (&no, "/7/1/0/5", yes[2][0][0].clone()),
    ] {
        let mut bad = base.clone();
        *bad.pointer_mut(ptr).unwrap() = value;
        assert!(run(&bad).is_err(), "{ptr}");
    }
}

#[test]
fn schedule_marker_is_required_in_both_directions() {
    let mut g = json!({"files":{}});
    let mut v = json!({"raw":{"columns":[null,null,null,{},[],["heap"],{}]}});
    for f in [
        super::super::ACCESS_FILE,
        resident::FILE,
        super::super::heap::FILE,
        super::super::bindings::FILE,
    ] {
        g["files"][f] = json!(1);
    }
    assert!(super::super::version(&g, &v).is_ok());
    g["files"][FILE] = json!(1);
    assert!(super::super::version(&g, &v).is_err());
    v["raw"]["columns"].as_array_mut().unwrap().push(json!([]));
    assert!(super::super::version(&g, &v).is_ok());
    g["files"].as_object_mut().unwrap().remove(FILE);
    assert!(super::super::version(&g, &v).is_err());
}
