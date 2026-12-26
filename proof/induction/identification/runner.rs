mod witness {
    use crate::{Agent, Plan, compile, kernel::coefficients};
    use serde_json::{Value, from_value, json};
    use std::{collections::BTreeSet, env, fmt::Write, fs, sync::Mutex};

    type Row = [u64; 2];
    type Nodes = Vec<Vec<u64>>;
    type Label = (u64, u64, u64, u64, u64, Vec<u64>);
    static SOURCE: Mutex<Option<Vec<u8>>> = Mutex::new(None);

    pub(crate) fn capture(src: &[u8]) {
        assert!(SOURCE.lock().unwrap().replace(src.to_vec()).is_none());
    }

    fn list(v: &Value) -> &[Value] {
        v.as_array().unwrap()
    }

    fn wire(rows: &[Row]) -> Value {
        json!(
            rows.iter()
                .map(|[x, y]| json!([[x], y]))
                .collect::<Vec<_>>()
        )
    }

    fn examples(rows: &[Row]) -> String {
        let fields = rows
            .iter()
            .map(|[x, y]| format!("⟨[{x}],.num {y}⟩"))
            .collect::<Vec<_>>();
        format!("[{}]", fields.join(","))
    }

    fn observed(y: Option<u64>) -> String {
        y.map_or_else(|| "none".into(), |v| format!("(some (.num {v}))"))
    }

    fn derive(train: &[Row]) -> Option<(u64, u64)> {
        let mut a = *train.first()?;
        let mut b = *train.iter().find(|b| a[0] != b[0])?;
        if a[0] > b[0] {
            std::mem::swap(&mut a, &mut b);
        }
        let dx = b[0] - a[0];
        let dy = b[1].checked_sub(a[1])?;
        if !dy.is_multiple_of(dx) {
            return None;
        }
        let slope = dy / dx;
        let bias = a[1].checked_sub(a[0].checked_mul(slope)?)?;
        train
            .iter()
            .all(|[x, y]| x.checked_mul(slope).and_then(|z| z.checked_add(bias)) == Some(*y))
            .then_some((slope, bias))
    }

    fn request(agent: &mut Agent, mut q: Value) -> Value {
        q["tokens"] = json!(1536);
        q["remaining"] = json!(65536);
        q["reserve"] = json!(512);
        if q.get("take").is_none() {
            q["take"] = json!(12);
        }
        let mut reply = agent.request(&json!([52, q])).unwrap();
        assert_eq!(reply[0], 52);
        assert!(
            reply[1]["ref"].is_u64() && reply[1]["next"].is_null(),
            "{reply}"
        );
        reply[1].take()
    }

    fn compile_request(body: &Nodes) -> Value {
        let mut nodes = json!(body);
        for node in nodes.as_array_mut().unwrap() {
            node[0] = json!(match node[0].as_u64().unwrap() {
                1 => "const",
                10 => "arg",
                32 => "add",
                34 => "mul",
                _ => unreachable!(),
            });
        }
        json!({"call":"compile","args":nodes})
    }

    fn learned(agent: &mut Agent, h: &[Row]) -> Nodes {
        let ops = (32..=46).collect::<Vec<_>>();
        let result = agent
            .request(&json!([24, wire(h), [0, 1, 2], ops, 8192]))
            .unwrap();
        assert_eq!(result[0], 24);
        let mut body = vec![vec![10, 0]];
        body.extend(from_value::<Nodes>(result[2][5].clone()).unwrap());
        body
    }

    fn eval(p: &Plan, x: u64) -> crate::R<u64> {
        p.eval_with(&[x], &[]).map(|ys| {
            assert_eq!(ys.len(), 1);
            assert_eq!(ys[0][0], 0);
            ys[0][1].as_u64().unwrap()
        })
    }

include!("runner/evidence.rs");

    pub(crate) fn run() -> Value {
        let dir = "proof/induction/identification";
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(format!("{dir}/scope.json")).unwrap())
                .unwrap();
        let samples: Vec<u64> = from_value(manifest["probes"].clone()).unwrap();
        let mut e = Evidence {
            text: format!(
                "import Trials\nnamespace Identification\ndef probes : List UInt64 := {samples:?}\n"
            ),
            samples,
            ..Default::default()
        };
        for spec in list(&manifest["chains"]) {
            e.chain(spec);
        }
        for spec in list(&manifest["pairs"]) {
            e.pair(spec);
        }
        e.conclude(dir, &manifest)
    }
}

fn main() {
    println!("{}", witness::run());
}
