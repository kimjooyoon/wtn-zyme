use super::{PAIRS, Result, Row, Value, check, json};
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/pair_delta.smt2",
    include_bytes!("../../../../../proof/ledger/pair_delta.smt2"),
);
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/delta.rs";

pub(super) fn parameters(rows: &[Row]) -> Result<(u64, [u64; 4])> {
    check(rows.len() == PAIRS, "delta_count")?;
    let mut low = [u64::MAX; 4];
    let mut unit = 4096;
    for (i, r) in rows.iter().enumerate() {
        check(
            r[0] == i as u64 && r[1] == (i % 2) as u64 && !r[2..].contains(&0),
            "delta_order",
        )?;
        if (r[3] | r[5]) & 4095 != 0 {
            unit = 1;
        }
        for (dest, value) in low.iter_mut().zip(&r[2..]) {
            *dest = (*dest).min(*value);
        }
    }
    Ok((unit, low))
}

pub(super) fn encode(rows: &[Row]) -> Result<Value> {
    let (unit, low) = parameters(rows)?;
    let scale = [1, unit, 1, unit];
    let data: Vec<[u64; 4]> = rows
        .iter()
        .map(|r| std::array::from_fn(|j| (r[j + 2] - low[j]) / scale[j]))
        .collect();
    Ok(json!([1, unit, low, data]))
}

fn array<const N: usize>(v: &Value) -> Result<[u64; N]> {
    let a = v.as_array().filter(|a| a.len() == N).ok_or("delta_width")?;
    let mut out = [0; N];
    for (to, from) in out.iter_mut().zip(a) {
        *to = from.as_u64().ok_or("delta_uint")?;
    }
    Ok(out)
}

pub(super) fn decode(v: &Value) -> Result<Vec<Row>> {
    let a = v.as_array().ok_or("delta_shape")?;
    if a.len() == PAIRS {
        return a.iter().map(array).collect();
    }
    let [version, unit, low, values] = a.as_slice() else {
        return Err("delta_size".into());
    };
    check(*version == 1, "delta_version")?;
    let unit = unit
        .as_u64()
        .filter(|u| matches!(u, 1 | 4096))
        .ok_or("delta_unit")?;
    let scale = [1, unit, 1, unit];
    let low = array::<4>(low)?;
    let data = values
        .as_array()
        .filter(|a| a.len() == PAIRS)
        .ok_or("delta_rows")?;
    let mut rows = Vec::with_capacity(PAIRS);
    for (i, d) in data.iter().enumerate() {
        let d = array::<4>(d)?;
        let mut row = [i as u64, (i % 2) as u64, 0, 0, 0, 0];
        for j in 0..4 {
            row[j + 2] = d[j]
                .checked_mul(scale[j])
                .and_then(|v| v.checked_add(low[j]))
                .ok_or("delta_overflow")?;
        }
        rows.push(row);
    }
    check(parameters(&rows)? == (unit, low), "delta_canonical")?;
    Ok(rows)
}

const TABLES: [&str; 2] = ["/2", "/4/2"];

fn entries<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    Ok(v.pointer(key)
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty() && a.len() <= 90)
        .ok_or("delta_entries")?)
}

pub(super) fn compact(v: &mut Value) -> Result<()> {
    for key in TABLES {
        for entry in v
            .pointer_mut(key)
            .and_then(Value::as_array_mut)
            .ok_or("delta_group")?
        {
            if entry[1].as_array().is_some_and(|v| v.len() == 1) {
                continue;
            }
            let original = decode(&entry[1])?;
            let packed = encode(&original)?;
            check(decode(&packed)? == original, "delta_loss")?;
            entry[1] = packed;
        }
    }
    Ok(())
}

pub(super) fn version(g: &Value, v: &Value) -> Result<()> {
    let needed = g["files"].get(FILE).is_some();
    if !needed && v.pointer("/4/2").is_none() {
        return Ok(());
    }
    for key in TABLES {
        for entry in entries(v, key)? {
            let a = entry[1].as_array().ok_or("delta_array")?;
            if key == TABLES[0] && a.len() == 1 {
                continue;
            }
            check(a.len() == if needed { 4 } else { PAIRS }, "delta_binding")?;
        }
    }
    Ok(())
}

fn summary(v: &Value) -> Result<Value> {
    let mut summary = vec![json!([
        "pair_storage",
        "layout",
        ["entries", "pairs", "expanded_B", "packed_B", "stored_B"],
        [1, "peak_stride_B", "minima", "deltas"],
        ["before_ns", "before_B", "after_ns", "after_B"],
        ["index", "index%2"],
        ["decode", 13, 83, "receipt", "table", "entry"]
    ])];
    for (index, key) in TABLES.into_iter().enumerate() {
        let mut totals = [0usize; 5];
        for e in entries(v, key)? {
            if index == 0 && e[1].as_array().is_some_and(|a| a.len() == 1) {
                continue;
            }
            let rows = decode(&e[1])?;
            let packed = encode(&rows)?;
            check(decode(&packed)? == rows, "delta_compare")?;
            totals[0] += 1;
            totals[1] += rows.len();
            totals[2] += serde_json::to_vec(&rows)?.len();
            totals[3] += serde_json::to_vec(&packed)?.len();
            totals[4] += serde_json::to_vec(&e[1])?.len();
        }
        summary.push(json!([
            "pair_storage",
            index,
            (["columns", "resident"][index]),
            totals,
            format!("/ledger/raw/columns{key}")
        ]));
    }
    Ok(json!(summary))
}

pub(super) fn pages(v: &Value, out: &mut Vec<Value>) -> Result<()> {
    if v[4][2][0][1].as_array().is_some_and(|a| a.len() == 4) {
        out.extend(
            summary(v)?
                .as_array()
                .ok_or("delta_report")?
                .iter()
                .cloned(),
        );
    }
    Ok(())
}

pub(in crate::native) fn read(file: &str, args: &[String]) -> Result<Value> {
    let mut doc = crate::record::record(&crate::gate::read(file, 1 << 20)?)?;
    let value = match doc.get_mut("ledger") {
        Some(v) => v.take(),
        None => doc,
    };
    let restored = super::super::receipt::wire::decode(value)?;
    let receipt = &restored;
    let binding = &receipt["binding"];
    super::super::receipt::verify(binding, receipt)?;
    let v = &receipt["raw"]["columns"];
    let value = match args {
        [] => summary(v)?,
        [table, index] => {
            let which = table.parse::<usize>()?;
            let key = TABLES.get(which).ok_or("delta_table")?;
            let pos = index.parse::<usize>()?;
            let e = entries(v, key)?.get(pos).ok_or("delta_index")?;
            let rows = if which == 0 && e[1].as_array().is_some_and(|a| a.len() == 1) {
                vec![array::<6>(&e[1][0])?]
            } else {
                decode(&e[1])?
            };
            let subject = if which == 0 {
                &e[0][0]
            } else {
                &v[4][1][e[0].as_u64().ok_or("delta_subject")? as usize][0]
            };
            json!([table, index, subject, rows])
        }
        _ => return Err("delta_args".into()),
    };
    Ok(
        json!({"source":binding["source"],"replay":value,"authority":[],"dispatch":false,"promote":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        (0..PAIRS as u64)
            .map(|i| {
                [
                    i,
                    i % 2,
                    2_100_304 - i,
                    4096 * (1024 + i % 3),
                    u64::MAX - 31 + i,
                    4096 * 512,
                ]
            })
            .collect()
    }

    #[test]
    fn preserve_order_extremes_and_byte_peaks() {
        let mut r = rows();
        for unit in [4096, 1] {
            let encoded = encode(&r).unwrap();
            assert_eq!(encoded[1], unit);
            assert_eq!(decode(&encoded).unwrap(), r);
            assert_eq!(decode(&json!(r)).unwrap(), r);
            assert!(
                serde_json::to_vec(&encoded).unwrap().len() < serde_json::to_vec(&r).unwrap().len()
            );
            r[6][5] += 1;
        }
        r.swap(2, 4);
        assert!(encode(&r).is_err());
        r.swap(2, 4);
        r[0][1] = 1;
        assert!(encode(&r).is_err());
    }

    #[test]
    fn reject_noncanonical_partial_overflow_or_misordered() {
        let v = encode(&rows()).unwrap();
        for (ptr, x) in [
            ("/0", json!(2)),
            ("/1", json!(2)),
            ("/2/0", json!(0)),
            ("/3/0/2", json!(32)),
            ("/3/0/1", json!(u64::MAX)),
            ("/3/0/0", json!(-1)),
            ("/3/30", json!([])),
            ("/3/30/0", json!(1)),
            ("/3", json!([])),
        ] {
            let mut bad = v.clone();
            *bad.pointer_mut(ptr).unwrap() = x;
            assert!(decode(&bad).is_err(), "{ptr}");
        }
    }

    #[test]
    fn only_full_ordered_pairs_change_shape_and_revision_guards_both_tables() {
        let a = rows();
        let mut b = a.clone();
        b[17][3] += 7;
        let control = json!([a[0]]);
        let mut v = json!([
            null,
            null,
            [[["step"], a], [["control"], control]],
            null,
            [null, null, [[0, b]]]
        ]);
        let old = v.clone();
        let mut g = json!({"files":{}});
        version(&g, &v).unwrap();
        compact(&mut v).unwrap();
        assert_eq!(v[2][1][1], control);
        assert!(version(&g, &v).is_err());
        g["files"][FILE] = json!(1);
        assert!(version(&g, &old).is_err());
        version(&g, &v).unwrap();
        for i in ["/2/0", "/4/2/0"] {
            let get = |d: &Value| super::super::points(d.pointer(i).unwrap()).unwrap();
            assert_eq!(get(&v), get(&old));
            let mut bad = v.clone();
            *bad.pointer_mut(i).unwrap() = old.pointer(i).unwrap().clone();
            assert!(version(&g, &bad).is_err());
        }
        let report = summary(&v).unwrap();
        for i in [1, 2] {
            assert_eq!(report[i][3][1], PAIRS);
            assert_eq!(report[i][3][3], report[i][3][4]);
            assert_eq!(report[i][3][2], summary(&old).unwrap()[i][3][4]);
        }
    }
}
