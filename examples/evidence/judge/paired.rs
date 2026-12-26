fn mid<const N: usize>(v: &Value) -> u64 {
    let xs = array(v, N);
    med::<N>(std::array::from_fn(|i| num(&xs[i])))
}

fn sample(raw: &Value, key: &str, metric: usize) -> u64 {
    let (name, summary) = if metric == 1 {
        ("samples_ns", "cold_ns")
    } else {
        ("samples_rss", "peak_rss_bytes")
    };
    let value = mid::<5>(&raw[name][key]);
    if raw.get("n").is_some() {
        assert_eq!(raw[summary][key], value);
    }
    value
}

pub(super) fn combined(raw: &Value) -> Value {
    let pair = |key: &str, add: bool| -> [u64; 5] {
        let [write, read] = ["wtn.add", "wtn.snapshot"].map(|k| array(&raw[key][k], 5));
        std::array::from_fn(|i| {
            let (a, b) = (num(&write[i]), num(&read[i]));
            assert!(a > 0 && b > 0);
            if add {
                a.checked_add(b).unwrap()
            } else {
                a.max(b)
            }
        })
    };
    let times = pair("samples_ns", true);
    let peaks = pair("samples_rss", false);
    json!([times, peaks, [med(times), med(peaks)]])
}

pub(super) fn choose(c: &mut Channel, raw: &Value, base: u64) -> Value {
    assert_eq!(raw["repeats"], 5);
    let code = &c.call(&json!([19, file("ci/5.json")]))[1];
    let [a, b, x, y] = [base, base + 2]
        .map(|i| {
            let key = format!("bridge.{i}");
            [sample(raw, &key, 1), sample(raw, &key, 4)]
        })
        .as_flattened()
        .try_into()
        .unwrap();
    let selected =
        base + 2 * u64::from(u128::from(a) * u128::from(b) >= u128::from(x) * u128::from(y));
    let trace = c.call(&json!([34, code, [a, b, x, y, base], []]));
    assert_eq!(trace[3], json!([1, [[0, selected]]]));
    json!([selected, [a, b, x, y], trace])
}
