mod unpinned {
    use crate::{Op, Plan};
    include!(env!("REUSE_UNPINNED"));
    pub fn run(p: &Plan) -> (Vec<u16>, usize) {
        layout(p)
    }
}

mod double {
    use crate::{Op, Plan};
    include!(env!("REUSE_DOUBLE"));
    pub fn run(p: &Plan) -> (Vec<u16>, usize) {
        layout(p)
    }
}

mod reuse {
    use crate::{Agent, Kernel, Op, Plan, R, calc, compile, double, kernel, unpinned};
    use serde_json::{Value, from_value, json};
    use std::{collections::BTreeSet, env, fmt::Write, fs};

    type Slots = (Vec<u16>, usize);
    type Rows = Vec<Vec<u64>>;
    type Label = (u64, u64, u64, u64, u64, Vec<u64>);
    const OPS: [&str; 15] = [
        "add", "sub", "mul", "ge", "min", "max", "div", "rem", "eq", "and", "or", "sat", "dist",
        "gate", "xor",
    ];

    fn image(p: &Plan, (slots, count): &Slots) -> String {
        let mut rows = vec![];
        assert_eq!(slots.len(), p.graph.code.len());
        assert!(slots.iter().all(|&k| (k as usize) < *count));
        for (&d, &Op(o, x, y)) in slots.iter().zip(&p.graph.code) {
            let op = match o {
                1 => format!(".lit {x}"),
                10 => format!(".slot {x}"),
                32..=46 => format!(
                    ".bin .{} {} {}",
                    OPS[(o - 32) as usize],
                    slots[x as usize],
                    slots[y as usize]
                ),
                _ => unreachable!(),
            };
            rows.push(format!("⟨{d},{op}⟩"));
        }
        for &[t, k, z] in &p.graph.roots {
            assert_eq!(z, 0);
            let ty = match t {
                0 => "num",
                9 => "bit",
                _ => unreachable!(),
            };
            rows.push(format!("⟨0,.root .{ty} {}⟩", slots[k]));
        }
        format!("⟨{count},[{}]⟩", rows.join(","))
    }

    fn evaluate(p: &Plan, (slots, count): &Slots, args: &[u64]) -> R<Vec<u64>> {
        let mut b = vec![0; *count];
        for (&d, &Op(o, x, _)) in slots.iter().zip(&p.graph.code) {
            match o {
                1 => b[d as usize] = x,
                10 => b[d as usize] = args[x as usize],
                _ => (),
            }
        }
        for (i, (&d, &Op(o, x, y))) in slots.iter().zip(&p.graph.code).enumerate() {
            if o >= 32 {
                let a = b[slots[x as usize] as usize];
                let c = b[slots[y as usize] as usize];
                b[d as usize] = calc(o, a, c).ok_or((7, i))?;
            }
        }
        Ok(p.graph
            .roots
            .iter()
            .map(|r| b[slots[r[1]] as usize])
            .collect())
    }

    fn reference(p: &Plan, args: &[u64]) -> R<Vec<u64>> {
        Ok(p.eval_with(args, &[])?
            .into_iter()
            .map(|v| {
                if v[0] == 5 {
                    u64::from(v[1].as_bool().unwrap())
                } else {
                    assert_eq!(v[0], 0);
                    v[1].as_u64().unwrap()
                }
            })
            .collect())
    }

include!("runner/evidence.rs");

    fn program(n: usize, case: usize) -> Rows {
        let mut rows = match case {
            2 => vec![
                vec![10, 0],
                vec![10, 1],
                vec![44, 0, 1],
                vec![37, 2, 2],
                vec![44, 3, 1],
            ],
            3 | 4 => vec![
                vec![10, 1],
                vec![10, 0],
                vec![44, 0, 1],
                vec![1, 17],
                vec![37, 2, 3],
                vec![10, 2],
                vec![36, 2, 5],
                vec![44, 4, 6],
                vec![35, 4, 6],
                vec![40, 7, 3],
                vec![46, 8, 9],
                vec![41, 8, 9],
                vec![42, 10, 11],
                vec![45, 12, 7],
                vec![43, 7, 13],
                vec![34, 4, 3],
                vec![38, 15, 0],
                vec![39, 16, 5],
                vec![32, 17, 14],
                vec![33, 18, 14],
            ],
            _ => vec![vec![10, 0], vec![10, 1]],
        };
        for j in rows.len()..n {
            let index = j as u64;
            rows.push(if case >= 3 {
                vec![44, index - 1, 0]
            } else {
                vec![32, if j == 2 { 0 } else { index - 1 }, 1]
            });
        }
        let end = n as u64 - 1;
        match case {
            2 => rows.extend([vec![48, 3], vec![48, 4], vec![48, end]]),
            3 | 4 => rows.extend([vec![54, 12], vec![48, 13], vec![48, end], vec![48, end]]),
            _ => rows.extend([vec![48, 2], vec![48, end]]),
        }
        rows
    }

    pub fn run() -> Value {
        let mut e = Evidence {
            text: "import PackedPlan\nnamespace Reuse\n".into(),
            ..Default::default()
        };
        let mut a = Agent::open(None).unwrap();
        for (case, n) in [31usize, 32, 33, 64, 65].into_iter().enumerate() {
            let (p, layout) = e.packet(&mut a, program(n, case), n);
            let mut k = (p.kernel().unwrap(), p.prepare().unwrap());
            for size in [0usize, 1, 3, 7, 8, 63, 64, 65, 127, 128, 129, 193] {
                let good = (0..size as u64)
                    .map(|j| {
                        if case >= 3 {
                            vec![19 + j, 1 + j % 23, 9 + j % 13]
                        } else {
                            vec![41 + j, 3 + j % 5]
                        }
                    })
                    .collect::<Vec<_>>();
                e.compare(&p, &layout, &mut k, &good, None, size == 3);
                if size == 0 {
                    continue;
                }
                let mut points = BTreeSet::from([size - 1]);
                points.extend(
                    [0, 1, 7, 8, 63, 64, 65, 127, 128, 192]
                        .into_iter()
                        .filter(|&j| j < size),
                );
                for j in points {
                    let mut xs = good.clone();
                    xs[j] = match case {
                        0 | 1 => vec![u64::MAX - (n as u64 - 3), 1],
                        2 => vec![u64::MAX, 1],
                        _ if j % 2 == 0 => vec![4, 0, 9],
                        _ => vec![11, 8, 0],
                    };
                    e.compare(&p, &layout, &mut k, &xs, Some(j), size == 64 && j == 1);
                    e.compare(&p, &layout, &mut k, &good, None, false);
                    e.retries += 1;
                }
            }
        }
        e.finish()
    }
}

fn main() {
    println!("{}", reuse::run());
}
