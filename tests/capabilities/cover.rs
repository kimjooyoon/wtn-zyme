use super::*;
use wtn_zyme::proof_cover::ReplayCover;

fn sample() -> Value {
    let x = all(&mut fresh(), json!(["show", "replay_cover"]));
    let h = "0".repeat(64);
    let mut rows = x[2]["requests"].clone();
    let mut mixed = rows[0].clone();
    mixed["conditions"][1] = rows[1]["conditions"][1].clone();
    rows.as_array_mut().unwrap().push(mixed);
    json!([77, [h, null, h, h, h, h], rows, 256])
}

fn oracle(row: &Value) -> Value {
    let mut cells = Vec::new();
    for (j, c) in row["conditions"].as_array().unwrap().iter().enumerate() {
        let pass = j == 0 && c["policy"] == "tested";
        cells.push(
            json!({"name":c["name"],"policy":c["policy"],"result":"reproduced","records":[],
            "scope":if j==0{"tested"}else{"failed"},"local_passes":pass,"run":"x","key":"k"}),
        )
    }
    json!({"id":row["id"],"body":"same","environment":"local","items":cells,"retracted":false,"reproduced":true})
}

#[test]
fn graph_to_minimum_approved_rows_and_host_replay() {
    let mut a = fresh();
    let mut q = sample();
    let plan = a.request(&q).unwrap();
    assert_eq!(plan[2], json!([0, 1]));
    assert_eq!(plan[4][2], json!([[0, 0], [1, 1]]));
    assert_eq!(plan[5], false);
    assert_eq!(
        all(&mut a, json!(["show", 2051]))[1]["query"],
        json!(["work", "replay_cover"])
    );
    q[3] = json!(plan[3].as_u64().unwrap() - 1);
    let short = a.request(&q).unwrap();
    assert_eq!(plan[1], short[1]);
    assert!(short[4].is_null());
    let c = ReplayCover::compile(&q[1], &q[2]).unwrap();
    let expected = q[2]
        .as_array()
        .unwrap()
        .iter()
        .map(oracle)
        .collect::<Vec<_>>();
    let pages = vec![
        (&q[2][0], expected[0].clone()),
        (&q[2][1], expected[1].clone()),
    ];
    let n = serde_json::to_vec(&expected).unwrap().len();
    let pin = c.seal();
    assert_eq!(
        c.project(&q[1], pin, &pages, n),
        Some(serde_json::to_vec(&expected).unwrap())
    );
    assert!(c.project(&q[1], pin, &pages, n - 1).is_none());
    assert!(c.project(&q[1], "old", &pages, n).is_none());
    assert!(c.project(&q[1], pin, &pages[..1], n).is_none());
    for i in 0..6 {
        let mut live = q[1].clone();
        live[i] = if i == 1 {
            json!("alice")
        } else {
            json!("1".repeat(64))
        };
        assert!(c.owners(&live).is_none());
        assert!(c.project(&live, pin, &pages, n).is_none());
        assert_ne!(ReplayCover::compile(&live, &q[2]).unwrap().seal(), pin);
    }
    for change in 0..7 {
        let mut bad = pages.clone();
        match change {
            0 => bad.swap(0, 1),
            1 => bad[0].1["retracted"] = true.into(),
            2 => bad[0].1["items"][0]["policy"] = "proved".into(),
            3 => bad[0].1["reproduced"] = false.into(),
            4 => bad[1].1["items"][0]["local_passes"] = Value::Null,
            5 => bad[0].0 = &q[2][2],
            _ => bad[1].1["items"] = json!([]),
        }
        assert!(c.project(&q[1], pin, &bad, 1 << 20).is_none())
    }
}

#[test]
fn order_matters_to_output_but_cannot_expand_approval() {
    let mut a = fresh();
    let mut q = sample();
    q[2][2]["conditions"].as_array_mut().unwrap().reverse();
    assert_eq!(a.request(&q).unwrap()[4][2], json!([[1, 1], [0, 0]]));
    for change in 0..10 {
        let mut bad = q.clone();
        let v = &mut bad[2][2];
        match change {
            0 => v["text"] = "x".into(),
            1 => v["id"] = "v2".into(),
            2 => v["claim"] = "y".into(),
            3 => v["conditions"][0]["check"] = "has x".into(),
            4 => v["conditions"][0]["input"] = "input".into(),
            5 => v["conditions"][0]["scope"] = "failed".into(),
            6 => v["conditions"][0]["policy"] = "failed".into(),
            7 => v["conditions"][0]["environment"] = "bad name".into(),
            8 => bad[1][2] = "short".into(),
            _ => bad[2] = json!(vec![&q[2][0]; 17]),
        }
        assert!(a.request(&bad).is_err());
    }
}

#[test]
fn original_headers_including_excluded_records_are_atomic() {
    let q = sample();
    let requests = &q[2];
    let c = ReplayCover::compile(&q[1], requests).unwrap();
    let extra = json!({"name":"absent","policy":null,"local_passes":null,"result":"missing","check":"unused","input":"-","records":[]});
    let run = |i: usize| {
        let mut page = oracle(&requests[i]);
        page["retracted"] = true.into();
        page["reproduced"] = false.into();
        page["items"].as_array_mut().unwrap().push(extra.clone());
        page
    };
    let mut pages = vec![(&requests[0], run(0)), (&requests[1], run(1))];
    let expected = serde_json::to_vec(&[run(0), run(1), run(2)]).unwrap();
    assert_eq!(
        c.project(&q[1], c.seal(), &pages, expected.len()),
        Some(expected)
    );
    pages[1].1["items"][2]["name"] = "other".into();
    assert!(c.project(&q[1], c.seal(), &pages, 1 << 18).is_none());
}

#[test]
fn matching_atoms_with_different_results_cannot_be_shared() {
    let mut q = sample();
    q[2][1]["conditions"][1] = q[2][0]["conditions"][1].clone();
    q[2].as_array_mut().unwrap().truncate(2);
    let c = ReplayCover::compile(&q[1], &q[2]).unwrap();
    let mut seen = vec![(&q[2][0], oracle(&q[2][0])), (&q[2][1], oracle(&q[2][1]))];
    assert!(c.project(&q[1], c.seal(), &seen, 1 << 16).is_some());
    seen[1].1["items"][1]["run"] = "different".into();
    assert!(c.project(&q[1], c.seal(), &seen, 1 << 16).is_none());
}
