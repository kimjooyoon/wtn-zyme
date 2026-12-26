mod affine {
    use crate::{Agent, Op, Plan, compile, graph::Graph, kernel::affine_probe};
    use serde_json::{Value, from_value, json};
    use std::{collections::BTreeSet, env, fmt::Write, fs};

    type Rows = Vec<Vec<u64>>;
    type Label = (u64, u64, u64, u64, u64, Vec<u64>);
    type Form = (u128, u128);

    fn fixture(i: usize) -> (Rows, Option<Form>) {
        let x = vec![10, 0];
        let m = u64::MAX;
        let big = u128::from(m);
        let lit = |k| vec![1, k];
        let add = |l, r| vec![32, l, r];
        let mul = |l, r| vec![34, l, r];
        match i {
            0 => (vec![x], Some((1, 0))),
            1 => (vec![x, add(0, 0)], Some((2, 0))),
            2 => (vec![x, lit(2), mul(1, 0)], Some((2, 0))),
            3 => (vec![x, lit(3), mul(0, 1)], Some((3, 0))),
            4 => (vec![x, lit(1), add(0, 1)], Some((1, 1))),
            5 => (vec![x, lit(m), add(0, 1)], Some((1, big))),
            6 | 7 => {
                let k = i as u64 - 4;
                (
                    vec![x, lit(k), mul(0, 1), lit(m), add(2, 3)],
                    Some((k.into(), big)),
                )
            }
            8 => (vec![x, lit(1), add(0, 1), lit(2), mul(3, 2)], Some((2, 2))),
            9 => (vec![x, add(0, 0), lit(2), add(1, 2)], Some((2, 2))),
            10 => (vec![x, lit(m), mul(0, 1), add(2, 0)], Some((big + 1, 0))),
            11 => (
                vec![x, lit(m), mul(0, 1), lit(2), mul(2, 3)],
                Some((big * 2, 0)),
            ),
            12 => (
                vec![x, lit(m), add(0, 1), lit(1), add(2, 3)],
                Some((1, big + 1)),
            ),
            13 => (
                vec![x, lit(m), add(0, 1), lit(2), mul(2, 3)],
                Some((2, big * 2)),
            ),
            14 => (vec![x, mul(0, 0)], None),
            15 => (vec![x, lit(1), add(0, 1), lit(0), mul(2, 3)], None),
            16 => (vec![x, lit(0), mul(0, 1)], None),
            17 | 18 => {
                let k = i as u64 + 13;
                let mut code = vec![x, lit(1), add(0, 1)];
                for j in 1..k {
                    code.push(add(j + 1, 1));
                }
                (code, Some((1, k.into())))
            }
            19 | 20 => {
                let k = i as u64 + 44;
                let mut code = vec![x];
                for j in 0..k {
                    code.push(add(j, j));
                }
                (code, Some((1u128 << k, 0)))
            }
            _ => unreachable!(),
        }
    }

    fn request(agent: &mut Agent, mut q: Value) -> Value {
        q["remaining"] = json!(65536);
        q["reserve"] = json!(512);
        q["tokens"] = json!(1536);
        let mut out = agent.request(&json!([52, q])).unwrap();
        assert_eq!(out[0], 52);
        assert!(out[1]["fault"].is_null(), "{out}");
        out[1].take()
    }

    fn graph(agent: &mut Agent, i: usize, p: &Plan) -> u64 {
        let mut args = json!(fixture(i).0);
        for row in args.as_array_mut().unwrap() {
            row[0] = json!(match row[0].as_u64().unwrap() {
                10 => "arg",
                1 => "const",
                32 => "add",
                34 => "mul",
                _ => unreachable!(),
            });
        }
        let program = request(agent, json!({"call":"compile","args":args,"take":0}));
        let id = program["ref"].as_u64().unwrap();
        let mut page = request(agent, json!({"call":"graph","ref":id,"take":12}));
        let mut nodes = vec![];
        loop {
            let entries = page["data"].as_array().unwrap();
            assert!(!entries.is_empty() && entries.len() <= 12);
            nodes.extend_from_slice(entries);
            assert!(nodes.len() <= p.graph.code.len() + 1);
            if page["next"].is_null() {
                break;
            }
            let mut next = page["next"].take();
            assert_eq!(next["from"], nodes.len());
            next["take"] = json!(12);
            page = request(agent, next);
        }
        assert_eq!(json!(nodes), p.graph()[2]);
        id
    }

    fn run(p: &Plan, x: u64) -> crate::R<u64> {
        p.eval_with(&[x], &[]).map(|ys| {
            assert_eq!(ys.len(), 1);
            assert_eq!(ys[0][0], 0);
            ys[0][1].as_u64().unwrap()
        })
    }

include!("runner/evidence.rs");

    pub(crate) fn run_all() -> Value {
        let mut e = Evidence {
            text: "import Capture\nnamespace AffineDAG\n".into(),
            ..Default::default()
        };
        let plans = (0..21).map(|i| e.packet(i)).collect::<Vec<_>>();
        for (i, p) in plans.iter().enumerate() {
            e.scalar(p, i);
            e.batches(p, i);
        }
        for (l, r) in [
            (1, 2),
            (1, 3),
            (0, 4),
            (6, 7),
            (8, 9),
            (10, 11),
            (12, 13),
            (12, 5),
            (17, 18),
            (19, 20),
            (20, 10),
            (19, 11),
            (11, 12),
        ] {
            e.compare(&plans, l, r);
        }
        e.mutant(&plans, 14, 0, 2);
        e.mutant(&plans, 15, 16, u64::MAX);
        e.dead();
        e.conclude()
    }
}

fn main() {
    println!("{}", affine::run_all());
}
