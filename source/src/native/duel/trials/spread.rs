use super::{GATHER_ID, REVIEW_ID, Result, Row, Value, json};
use crate::native::duel::{CLOSE_IDS, FLIGHT_IDS};
use std::cmp::Reverse;

fn pointers(id: &str, series: &Value) -> Result<Value> {
    if super::super::columns::ids(true, true, true, true).any(|s| s == id) {
        let i = super::super::columns::index(series, id).ok_or("delivery_step")?;
        let mode = super::super::columns::schedule::mode(series, i);
        return Ok(json!([
            [format!("/ledger/raw/columns/2/{i}/1")],
            if series[2][i][1].as_array().is_some_and(|r| r.len() == 4) {
                "delta_1_ns_B"
            } else {
                "ns_B"
            },
            [
                "pair",
                "candidate_first",
                "ns71",
                "B71",
                format!("ns{mode}"),
                format!("B{mode}")
            ]
        ]));
    }
    if let Some(i) = crate::native::duel::epoch_ids().position(|v| v == id) {
        return Ok(json!([
            [format!("/ledger/raw/epochs/2/{i}/1")],
            "ns_max_B",
            ["pair", 2, "arm0", ["ns", "worker_B", "WTN_or_103_B"]]
        ]));
    }
    if id == GATHER_ID {
        return Ok(json!([
            ["/ledger/raw/gather/rows/2/2", "/ledger/raw/gather/rows/3/2"],
            "sum_ns_max_B",
            [[2, 3], [6, 7]]
        ]));
    }
    let path = if id == REVIEW_ID {
        "/ledger/raw/paired/2".to_string()
    } else {
        let (name, i) = [
            ("flights", FLIGHT_IDS.as_slice()),
            ("close", CLOSE_IDS.as_slice()),
        ]
        .into_iter()
        .find_map(|(k, ids)| ids.iter().position(|s| *s == id).map(|i| (k, i)))
        .ok_or("trial_series")?;
        format!("/ledger/raw/{name}/1/{i}/1")
    };
    Ok(json!([
        [path],
        "ns_max_B",
        ["pair", 2, "arm0", ["ns", "worker_B", "WTN_B"]]
    ]))
}

pub(super) fn locate(id: &str, samples: &[Row], report: &Value, series: &Value) -> Result<Value> {
    let mut fields = Vec::new();
    for (arm, label) in ["baseline", "candidate"].into_iter().enumerate() {
        for (metric, name) in ["elapsed_ns", "peak_bytes"].into_iter().enumerate() {
            let stat = &report[label][metric];
            let bp = stat[5].as_u64().ok_or("spread_stat")?;
            let at = |v: &Value| -> Result<Value> {
                let r = samples
                    .iter()
                    .find(|r| *v == r[2 + arm * 2 + metric])
                    .ok_or("spread_index")?;
                Ok(json!([r[0], v]))
            };
            fields.push((
                Reverse(bp),
                json!([label, name, bp, at(&stat[0])?, at(&stat[4])?]),
            ));
        }
    }
    fields.sort_by_key(|item| item.0);
    Ok(json!([
        report["limit_bp"],
        pointers(id, series)?,
        fields.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
    ]))
}

#[test]
fn paired_extrema_keep_original_indices_including_ties_and_sub_tick_overruns() -> Result<()> {
    let mut a = (0u64..31)
        .map(|i| [i, i % 2, 10_000, 500, 1_000_000, 100])
        .collect::<Vec<_>>();
    a[30][4] += 30_001;
    a[19][3] = 515;
    a[29][3] = 515;
    a[1][2] = 9_999;
    let report = super::choice::assess(&a).unwrap();
    let ranges = locate(CLOSE_IDS[4], &a, &report, &Value::Null)?;
    assert_eq!(ranges[1][0][0], "/ledger/raw/close/1/4/1");
    assert_eq!(
        ranges[2][0],
        json!([
            "candidate",
            "elapsed_ns",
            301,
            [0, 1_000_000],
            [30, 1_030_001]
        ])
    );
    assert_eq!(
        ranges[2][1],
        json!(["baseline", "peak_bytes", 300, [0, 500], [19, 515]])
    );
    assert_eq!(ranges[2][2][3], json!([1, 9999]));
    assert_eq!(
        pointers(FLIGHT_IDS[1], &Value::Null)?[0][0],
        "/ledger/raw/flights/1/1/1"
    );
    assert_eq!(
        pointers(GATHER_ID, &Value::Null)?[0]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(locate("unbound", &a, &report, &Value::Null).is_err());
    assert!(locate(REVIEW_ID, &a[..30], &report, &Value::Null).is_err());
    Ok(())
}

#[test]
fn delivery_pointer_follows_unique_identity_in_the_observation() -> Result<()> {
    let id = super::super::columns::ids(true, true, true, true)
        .next()
        .ok_or("delivery_id")?;
    let mut series = json!([null, null, [[["other"], []], [[id], []]]]);
    assert_eq!(pointers(id, &series)?[0][0], "/ledger/raw/columns/2/1/1");
    series[2].as_array_mut().unwrap().swap(0, 1);
    assert_eq!(pointers(id, &series)?[0][0], "/ledger/raw/columns/2/0/1");
    assert_eq!(pointers(id, &series)?[1], "ns_B");
    series[2][0][1] = json!([1, 4096, [1, 2, 3, 4], []]);
    assert_eq!(pointers(id, &series)?[1], "delta_1_ns_B");
    series[2][1][0][0] = json!(id);
    assert!(pointers(id, &series).is_err());
    assert!(pointers(id, &Value::Null).is_err());
    Ok(())
}
