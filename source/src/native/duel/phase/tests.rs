use super::*;

fn fixture() -> Value {
    let mut series = vec![];
    for i in 0..6 {
        let p = Prepared::new(1 << (i / 2), i % 2).unwrap();
        let rows: Vec<_> = (0..PAIRS)
            .map(|j| [j, j % 2, 100_000, 10_000, 100, 10])
            .collect();
        series.push(json!([
            hash(&serde_json::to_vec(&p.id).unwrap()),
            200,
            rows
        ]));
    }
    json!([control(None).unwrap(), series])
}

#[test]
fn proof_and_program_must_match_every_arm() {
    let raw = fixture();
    let pages = replay(&raw).unwrap();
    for row in &pages {
        assert!(serde_json::to_vec(row).unwrap().len() < 512);
    }
    let selected: Vec<_> = pages.iter().filter(|r| r[2] == "route").collect();
    assert_eq!(selected.len(), 3);
    assert!(selected.iter().all(|p| p[3]["selected"] == 112
        && p[3]["speed_1000x"] == true
        && p[3]["memory_1000x"] == true
        && p[3]["dispatch"] == false));
    for ptr in [
        "/0/0",
        "/0/2/1",
        "/1/0/0",
        "/1/3/1",
        "/1/4/2/0/1",
        "/1/5/2/30/3",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = Value::Null;
        assert!(replay(&bad).is_err(), "{ptr}");
    }
    let mut bad = raw.clone();
    bad[1].as_array_mut().unwrap().swap(0, 1);
    assert!(replay(&bad).is_err());
    let mut bad = raw;
    bad[1][1][2].as_array_mut().unwrap().pop();
    assert!(replay(&bad).is_err());
}

#[test]
fn uncertain_holdout_rejects_the_corresponding_route_only() {
    let mut raw = fixture();
    raw[1][3][2][12][5] = 11.into();
    let pages = replay(&raw).unwrap();
    let selected: Vec<_> = pages.iter().filter(|r| r[2] == "route").collect();
    let pick = &selected[1];
    assert_eq!(pick[1], "phases");
    assert_eq!(pick[3]["decision"], "holdout");
    assert_eq!(pick[3]["speed_1000x"], false);
    assert_eq!(pick[3]["memory_1000x"], false);
    assert!(pick[3]["selected"].is_null());
    assert_eq!(selected[0][3]["selected"], 112);
    assert_eq!(selected[2][3]["selected"], 112);
}

#[test]
fn phase_is_bound_to_the_parent_receipt() {
    let v = fixture();
    let b = json!({});
    let mut r = json!({"columns":[],"epochs":[],"fused":[],"scatter":[],"scale":[],"close":[],"flights":[]});
    let before = super::super::trials::seal(&b, "arm64_linux", &r).unwrap();
    r["phase"] = v.clone();
    let full = super::super::trials::seal(&b, "arm64_linux", &r).unwrap();
    assert_ne!(before, full);
    r["phase"][1][1][1] = 300.into();
    assert_ne!(
        full,
        super::super::trials::seal(&b, "arm64_linux", &r).unwrap()
    );
    assert!(super::super::trials::seal(&b, "arm64_linux", &json!({"phase":v})).is_err());
}
