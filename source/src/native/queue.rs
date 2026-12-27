use crate::record::{digest, record};
use crate::{Result, Value, json};
use std::{fs, io::Read};

pub(super) const PROTOCOLS: [&str; 3] = ["2025-03-26", "2025-06-18", "2025-11-25"];
const WIDTHS: [u64; 13] = [
    256, 1024, 4094, 4095, 4096, 4097, 5572, 8191, 8192, 8193, 16384, 32768, 65536,
];
const FIELDS: [&str; 6] = [
    "request_B",
    "accepted",
    "refused",
    "silent",
    "response_sum_B",
    "feedback_peak_B",
];

fn read(path: &str, limit: u64) -> Result<Value> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > limit {
        return Err("queue_file".into());
    }
    let mut raw = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 != meta.len() {
        return Err("queue_size".into());
    }
    record(&raw)
}

fn summaries(fixtures: &Value, checkpoint: &Value, session: &Value) -> Result<Value> {
    let suite = &fixtures["suite"];
    let e = &checkpoint["execution"];
    let metrics = [
        &e["vectors"]["accepted"],
        &e["vectors"]["rejected"],
        &e["crash"]["comparisons"],
        &e["crash"]["equalities"],
        &e["spans"]["cuts"],
        &e["spans"]["replies"],
        &e["original"]["cases"],
        &e["original"]["wtn_calls"],
        &e["original"]["zyme_calls"],
    ];
    let checks = checkpoint["checks"].as_array().ok_or("queue_checks")?;
    let cuts = &checkpoint["restart"]["cuts"];
    let step = checkpoint.get("step").ok_or("queue_step")?;
    if !suite["ids"].is_u64()
        || !suite["cases"].is_u64()
        || !fixtures["overlap"].is_object()
        || suite["promote"] != false
        || !metrics.iter().all(|v| v.is_u64())
        || !(step.is_null() || step.is_u64())
        || !checkpoint["linked"].is_u64()
        || !cuts.as_array().is_some_and(|a| a.iter().all(Value::is_u64))
        || checkpoint["promote"] != false
        || !checkpoint["batch"].is_object()
        || !checks.iter().all(Value::is_string)
    {
        return Err("queue_preview".into());
    }
    let [kind, stamp, total, verdicts, ids, counts] =
        session.as_array().ok_or("queue_trial")?.as_slice()
    else {
        return Err("queue_trial".into());
    };
    if kind != "session"
        || !digest(stamp)
        || total != 27
        || verdicts != 3
        || *ids != json!([43, 55, 56, 516, 517, 519, 525, 527])
        || *counts != json!([3, 3, 3, 3, 3, 3, 3, 3])
    {
        return Err("queue_trial".into());
    }
    Ok(json!([
        [
            suite["ids"],
            suite["cases"],
            fixtures["overlap"],
            suite["promote"]
        ],
        metrics,
        [
            step,
            checkpoint["linked"],
            cuts,
            checkpoint["promote"],
            checkpoint["batch"],
            checks.len()
        ],
        [total, verdicts]
    ]))
}

pub(super) fn previews() -> Result<Value> {
    summaries(
        &read("target/evidence/fixtures.json", 1 << 16)?,
        &read("target/evidence/checkpoint.json", 1 << 20)?,
        &read("target/evidence/53.json", 1 << 16)?,
    )
}

fn validate(frames: &Value) -> Result<()> {
    let rows = frames["rows"].as_array().ok_or("trial_rows")?;
    if frames.as_object().map(|o| o.len()) != Some(8)
        || frames["v"] != 1
        || frames["protocols"] != json!(PROTOCOLS)
        || frames["lf_B"] != json!([8192, 65536])
        || frames["sessions"] != 780
        || frames["closed"] != 4
        || frames["fields"] != json!(FIELDS)
        || !digest(&frames["sha256"])
        || rows.len() != WIDTHS.len()
    {
        return Err("trial_frames".into());
    }
    let mut sums = [None; 2];
    for (row, width) in rows.iter().zip(WIDTHS) {
        let [request, accepted, refused, silent, bytes, peak] =
            row.as_array().ok_or("trial_row")?.as_slice()
        else {
            return Err("trial_row".into());
        };
        let over = width > 8192;
        let sum = bytes.as_u64().filter(|&n| n > 0).ok_or("trial_bytes")?;
        if request != width
            || accepted != if over { 0 } else { 48 }
            || refused != if over { 48 } else { 0 }
            || silent != 12
            || peak.as_u64().is_none_or(|n| n == 0)
            || *sums[usize::from(over)].get_or_insert(sum) != sum
        {
            return Err("trial_row".into());
        }
    }
    Ok(())
}

fn join(mut grid: Value, frames: Value) -> Result<Value> {
    validate(&frames)?;
    let each = &grid["each"];
    let schema = each["schema_B"]
        .as_u64()
        .filter(|&n| n > 0)
        .ok_or("trial_schema")?;
    let list = each["list_B"]
        .as_u64()
        .filter(|&n| n > schema)
        .ok_or("trial_list")?;
    if grid
        != json!({"v":1,"protocols":PROTOCOLS,"each":{
        "accepted":31,"rejected":369,"negative":17,"lexical":4,"session":1,"verdict_only":3,
        "schema_B":schema,"list_B":list,"live":{"extra_B":60,"extra_calls":0,"tag":[1,8192,65536]}}})
    {
        return Err("trial_grid".into());
    }
    grid["frames"] = frames;
    Ok(grid)
}

pub(super) fn trial() -> Result<Value> {
    join(
        read("target/trial-grid", 1 << 16)?,
        read("target/trial-frames", 1 << 16)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> Value {
        let rows = WIDTHS.map(|w| {
            if w <= 8192 {
                json!([w, 48, 0, 12, 123, w])
            } else {
                json!([w, 0, 48, 12, 456, w])
            }
        });
        json!({"v":1,"protocols":PROTOCOLS,"lf_B":[8192,65536],"sessions":780,"closed":4,
        "fields":FIELDS,"rows":rows,"sha256":"a".repeat(64)})
    }

    #[test]
    fn exact_threshold_rows_and_one_positive_response_sum_per_side() {
        let good = frames();
        validate(&good).unwrap();
        for (path, value) in [
            ("/v", json!(2)),
            ("/protocols/1", json!("other")),
            ("/lf_B/0", json!(8191)),
            ("/sessions", json!(779)),
            ("/closed", json!(3)),
            ("/fields/0", json!("width")),
            ("/sha256", json!("A".repeat(64))),
            ("/sha256", json!("0".repeat(63))),
            ("/rows/0/0", json!(1024)),
            ("/rows/8", json!([8192, 0, 48, 12, 123, 1])),
            ("/rows/9", json!([8193, 48, 0, 12, 456, 1])),
            ("/rows/1/3", json!(0)),
            ("/rows/0/4", json!(124)),
            ("/rows/12/4", json!(455)),
            ("/rows/9/4", json!(0)),
            ("/rows/5/5", json!(0)),
            ("/rows/3/5", json!(1.5)),
            ("/rows/4/4", json!("123")),
            ("/rows/0", json!([256, 48, 0, 12, 123])),
            ("/rows/0", json!([256, 48, 0, 12, 123, 1, 2])),
        ] {
            let mut altered = good.clone();
            *altered.pointer_mut(path).unwrap() = value;
            assert!(validate(&altered).is_err(), "{path}");
        }
        let mut extra = good.clone();
        extra["unrecognized"] = json!(true);
        assert!(validate(&extra).is_err());
        let mut altered = good.clone();
        let _ = altered["rows"].as_array_mut().unwrap().pop();
        assert!(validate(&altered).is_err());
        altered["rows"]
            .as_array_mut()
            .unwrap()
            .extend([good["rows"][12].clone(), Value::Null]);
        assert!(validate(&altered).is_err());
    }

    #[test]
    fn grid_keeps_each_and_attaches_one_valid_frame_record() {
        let grid = json!({"v":1,"protocols":PROTOCOLS,"each":{
            "accepted":31,"rejected":369,"negative":17,"lexical":4,"session":1,"verdict_only":3,
            "schema_B":500,"list_B":640,"live":{"extra_B":60,"extra_calls":0,"tag":[1,8192,65536]}}});
        let result = join(grid.clone(), frames()).unwrap();
        assert_eq!(result["each"], grid["each"]);
        assert_eq!(result["frames"], frames());
        assert!(join(result, frames()).is_err());
        let mut bad = grid.clone();
        bad["each"]["live"]["extra_calls"] = json!(1);
        assert!(join(bad, frames()).is_err());
        assert!(join(grid, json!({})).is_err());
    }

    #[test]
    fn exact_preview_order_includes_full_batch_and_all_cut_positions() {
        let fixtures =
            json!({"suite":{"ids":110,"cases":4096,"promote":false},"overlap":{"pinned":256}});
        let cp = json!({"step":null,"linked":11,"checks":["one","two"],"promote":false,
            "batch":{"size":11},"restart":{"cuts":[0,1,2,3]},"execution":{
                "vectors":{"accepted":1,"rejected":2},"crash":{"comparisons":3,"equalities":4},
                "spans":{"cuts":5,"replies":6},"original":{"cases":7,"wtn_calls":8,"zyme_calls":9}}});
        let session = json!([
            "session",
            "d".repeat(64),
            27,
            3,
            [43, 55, 56, 516, 517, 519, 525, 527],
            [3, 3, 3, 3, 3, 3, 3, 3]
        ]);
        assert_eq!(
            summaries(&fixtures, &cp, &session).unwrap(),
            json!([[110,4096,{"pinned":256},false],[1,2,3,4,5,6,7,8,9],
            [null,11,[0,1,2,3],false,{"size":11},2],[27,3]])
        );
        assert!(summaries(&fixtures, &cp, &json!([])).is_err());
        assert!(summaries(&fixtures, &json!({}), &session).is_err());
    }

    #[test]
    fn exactly_one_record_with_distinct_keys() {
        assert!(record(br#"{"a":["x:y","\\",{"q":"\""}]}"#).is_ok());
        for bad in [
            b"".as_slice(),
            b"{}\n[]",
            b"{}x",
            br#"{"v":1,"\u0076":2}"#,
            br#"[{"a":false,"a":true}]"#,
        ] {
            assert!(record(bad).is_err());
        }
    }
}
