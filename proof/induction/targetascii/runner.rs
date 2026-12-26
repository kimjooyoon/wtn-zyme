mod bounds;
mod wire;
use serde_json::{Value, json};
use std::{env, fmt::Write, fs};
use wire::{Pair, sha};

type Inputs = [Vec<u8>; 3];

fn allowed(bytes: &[u8], limit: usize, v1: bool) -> bool {
    !bytes.is_empty()
        && bytes.len() <= limit
        && std::str::from_utf8(bytes).is_ok_and(|s| {
            s.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '-' | '.')
                    || (v1 && (44032..=55203).contains(&(c as u32)))
            })
        })
}

fn expected([id, who, raw]: &Inputs, old: bool) -> Value {
    let valid = [
        allowed(id, 500, old),
        allowed(who, 100, old),
        !raw.is_empty(),
    ];
    if let Some(i) = valid.iter().position(|b| !*b) {
        return json!([-1, 27, i]);
    }
    let mut bytes = Vec::new();
    let mut offsets = Vec::new();
    for (i, name) in [b"prove", b"claim"].into_iter().enumerate() {
        let at = bytes.len();
        bytes.extend(name);
        for data in [id, who] {
            bytes.push(32);
            bytes.extend(data);
        }
        bytes.push(32);
        bytes.extend(hex::encode(raw).bytes());
        bytes.push(10);
        offsets.push([i + 3, at, bytes.len() - at]);
    }
    json!([46, bytes, offsets])
}

fn program(version: u8, literal: Option<&Inputs>) -> Value {
    let mut body: Vec<_> = [2, 1, 3]
        .iter()
        .enumerate()
        .map(|(i, k)| match literal {
            Some(a) => json!([0, k, a[i]]),
            None => json!([1, k]),
        })
        .collect();
    body.extend([json!([5, 8, [0, 1, 2]]), json!([5, 6, [0, 1, 2]])]);
    json!([version, body])
}

fn programs(pair: &mut Pair, input: Option<&Inputs>) -> [(Value, Value); 2] {
    let selected = input.map_or(json!([2, 1, 3]), |_| json!([]));
    let graph = json!([
        selected,
        [
            [2, [], null],
            [1, [], null],
            [3, [], null],
            [6, [0, 1, 2], [8, 2, null]],
            [6, [0, 1, 2], [6, 2, 3]]
        ],
        [3, 4]
    ]);
    [1, 2].map(|v| {
        let src = program(v, input);
        let ticket = pair.compile(&src);
        let refusal = input.map(|a| expected(a, v == 1)).filter(|r| r[0] == -1);
        if let Some(e) = refusal {
            assert_eq!(ticket, e)
        } else {
            assert_eq!(ticket[0], 45);
            assert_eq!(ticket[2], graph);
        }
        (src, ticket)
    })
}

fn compare(
    pair: &mut Pair,
    plans: &[(Value, Value); 2],
    input: &Inputs,
    literal: bool,
) -> [Value; 3] {
    let args = if literal { json!([]) } else { json!(input) };
    let [(v1, k1), (v2, k2)] = plans;
    let mut fetch = |p: &Value, t: &Value, old: bool| {
        if t[0] != 45 {
            return t.clone();
        }
        if old {
            pair.old.run(t, p, &args)
        } else {
            pair.now.run(t, p, &args)
        }
    };
    let prior = fetch(v1, k1, true);
    let replay = fetch(v1, k1, false);
    let current = fetch(v2, k2, false);
    assert_eq!(prior, expected(input, true));
    assert_eq!(prior, replay);
    assert_eq!(current, expected(input, false));
    if current[0] == 46 {
        assert_eq!(prior, current);
    }
    [prior, replay, current]
}

fn record(r: &Value) -> Value {
    if r[0] == 46 {
        json!([null, r[1], r[2][0][2]])
    } else {
        json!([r[2], [], 0])
    }
}

fn capture(input: &Inputs, results: &[Value; 3]) -> Value {
    let [a, b, c] = results.each_ref().map(record);
    json!([input, [a[0], b[0], c[0]], [a[1], b[1], c[1]], [a[2], c[2]]])
}

fn proof(cases: &[Value], limits: &str) -> String {
    let mut src = String::from(
        "import Bounds\nnamespace TargetAscii\nset_option maxRecDepth 8192\nset_option maxHeartbeats 8000000\ndef samples : List Capture := [\n",
    );
    let fault = |x: &Value| {
        if x.is_null() {
            String::from("none")
        } else {
            format!("some {x}")
        }
    };
    for (i, row) in cases.iter().enumerate() {
        let end = if i + 1 == cases.len() { "" } else { "," };
        let f = &row[0];
        let e = &row[1];
        let data = &row[2];
        writeln!(
            src,
            "  ⟨⟨{},{},{}⟩,{},{},{},{},{},{},{},{}⟩{end}",
            f[0],
            f[1],
            f[2],
            fault(&e[0]),
            fault(&e[1]),
            fault(&e[2]),
            data[0],
            data[1],
            data[2],
            row[3][0],
            row[3][1]
        )
        .unwrap()
    }
    src.push_str(
        "]\ntheorem accepted : samples.all checked = true := by decide +kernel
theorem verified : ∀ s ∈ samples, Verified s := all_verified accepted
",
    );
    src.push_str(limits);
    src.push_str(
        "run_cmd Rewards.audit [\x60\x60accepted,\x60\x60verified,\x60\x60boundaries]
end TargetAscii\n",
    );
    src
}

fn small_cases() -> Vec<Inputs> {
    let base = [b"A.01".to_vec(), b"Z-0".to_vec(), vec![0, 255, 32, 10]];
    let mut cases = vec![base.clone()];
    for bytes in [
        vec![],
        vec![95],
        vec![32],
        vec![0],
        vec![255],
        vec![45],
        vec![46],
        vec![234, 176, 128],
        vec![237, 158, 163],
        vec![234, 175, 191],
        vec![237, 158, 164],
        vec![234, 176],
        vec![226, 128, 139],
        vec![65, 204, 129],
        vec![239, 188, 161],
        vec![48, 234, 176, 128, 46],
        vec![237, 160, 128],
        vec![192, 174],
        vec![10, 35],
    ] {
        for i in 0..3 {
            let mut f = base.clone();
            f[i] = bytes.clone();
            cases.push(f);
        }
    }
    let mut both = base;
    both[0] = vec![234, 176, 128];
    both[1] = vec![237, 158, 163];
    cases.push(both);
    cases
}

fn index(value: &Value) -> usize {
    if value[0] == 46 {
        0
    } else {
        1 + value[2].as_u64().unwrap() as usize
    }
}

fn main() {
    let mut pair = Pair::new();
    let plans = programs(&mut pair, None);
    let [(v1, k1), (v2, k2)] = &plans;
    assert_ne!(k1[1], k2[1]);
    assert_eq!(pair.old.ask(json!([45, v2])), json!([-1, 4, 5]));
    for (p, t) in [(v1, k2), (v2, k1)] {
        assert_eq!(pair.now.run(t, p, &json!([])), json!([-1, 31, 0]));
    }
    let mut traces = Vec::new();
    let mut matrix = [[0usize; 4]; 4];
    let mut both = 0usize;
    let mut check = |x: Inputs, also_literal: bool, collect: bool| {
        let result = compare(&mut pair, &plans, &x, false);
        matrix[index(&result[0])][index(&result[2])] += 1;
        if also_literal {
            let lit = programs(&mut pair, Some(&x));
            assert_eq!(result, compare(&mut pair, &lit, &x, true));
            both += 1;
        }
        if collect {
            traces.push(capture(&x, &result))
        }
    };
    for x in small_cases() {
        check(x, true, true)
    }
    let basic = [b"Q".to_vec(), b"A".to_vec(), vec![0, 255]];
    for (slot, cap) in [(0, 500), (1, 100)] {
        for n in [1, cap - 1, cap, cap + 1] {
            let mut x = basic.clone();
            x[slot] = vec![90; n];
            check(x, true, false);
            if n >= 3 {
                let mut x = basic.clone();
                x[slot] = vec![45; n - 3];
                x[slot].extend([234, 176, 128]);
                check(x, true, false);
            }
        }
        for b in 0..=255 {
            let mut x = basic.clone();
            x[slot] = vec![48, b, 46];
            check(x, true, false);
        }
    }
    for (i, cp) in (44032..=55203).enumerate() {
        let mut x = basic.clone();
        x[i % 2] = char::from_u32(cp).unwrap().to_string().into_bytes();
        check(x, false, false);
    }
    let mut raw = basic;
    raw[2] = (0..=255).collect();
    check(raw, true, false);
    let mut report = json!({"rust":{"matrix":matrix,"cases":traces.len(),"sha256":sha(&serde_json::to_vec(&traces).unwrap()),
        "literal":both,"calls":[pair.old.calls,pair.now.calls],"pins":[k1[1],k2[1]],"cross_version":2}});
    if let Some(index) = env::args().nth(1).filter(|s| !s.is_empty()) {
        let n = index.parse::<usize>().unwrap();
        report["selected"] = json!([n, traces[n]]);
    }
    if let Some(path) = env::var_os("TARGET_TRACE") {
        let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
        let (observations, limits) = bounds::probe(&mut pair, &spec["bounds"]);
        report["budget"] = observations;
        fs::write(path, proof(&traces, &limits)).unwrap()
    }
    println!("{report}");
}
