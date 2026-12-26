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

    #[derive(Default)]
    struct Evidence {
        text: String,
        facts: BTreeSet<String>,
        details: Vec<Value>,
        positive: usize,
        linear: usize,
        queries: Vec<Value>,
        equal: usize,
        mismatch: usize,
        scalar: usize,
        failed: usize,
        batches: usize,
        first_faults: usize,
        trials: usize,
        rows: usize,
        rejected: usize,
        indices: BTreeSet<usize>,
    }

    impl Evidence {
        fn fact(&mut self, name: String, statement: String) {
            assert!(self.facts.insert(name.clone()));
            writeln!(self.text, "theorem {name} : {statement}").unwrap();
        }

        fn packet(&mut self, i: usize) -> Plan {
            let (mut job, form) = fixture(i);
            job.push(vec![48, job.len() as u64 - 1]);
            let mut agent = Agent::open(None).unwrap();
            let frame = agent.request(&json!([19, [1, 0, [], job]])).unwrap();
            let src: Vec<u8> = from_value(frame[1].clone()).unwrap();
            assert_eq!(frame, json!([19, src, 1, [], 0, []]));
            let p = compile(&src).unwrap();
            let artifact = p.artifact();
            let dag = p.graph();
            assert_eq!(
                agent.request(&json!([12, src])).unwrap(),
                json!([12, artifact])
            );
            assert_eq!(agent.request(&json!([4, src])).unwrap(), json!([4, dag]));
            let code: Rows = from_value(artifact[2].clone()).unwrap();
            let roots: Rows = from_value(artifact[3].clone()).unwrap();
            let nodes: Vec<Label> = from_value(dag[2].clone()).unwrap();
            let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
            assert_eq!(artifact, json!([4, [], code, roots, [], dag]));
            assert_eq!(dag, json!([1, 0, nodes, sinks]));
            assert_eq!(code.len() + 1, job.len());
            assert_eq!(p.positive_affine(), form.is_some());
            let expect = form
                .and_then(|(a, b)| Some((u64::try_from(a).ok()?, u64::try_from(b).ok()?)))
                .filter(|_| code.len() >= 2);
            let pair = affine_probe(&p.kernel().unwrap());
            assert_eq!(pair, expect);
            assert_eq!(affine_probe(&p.prepare().unwrap().bind(&p)), pair);
            writeln!(self.text, "def q{i} : Zyme.Packet := ⟨{job:?},{src:?},1,{code:?},{roots:?},{nodes:?},{sinks:?}⟩").unwrap();
            self.fact(
                format!("valid{i}"),
                format!("Zyme.check q{i} = some () := by decide +kernel"),
            );
            let positive = p.positive_affine();
            self.fact(
                format!("shape{i}"),
                format!("accepts (Lanes.plan q{i}) = {positive} := by decide +kernel"),
            );
            if let Some((a, b)) = form {
                self.positive += 1;
                writeln!(self.text, "def f{i} : Form := ⟨{a},{b},false⟩").unwrap();
                self.fact(
                    format!("ctx{i}"),
                    format!(
                        "Certificate .compare q{i} f{i} := certify valid{i} (by decide +kernel)"
                    ),
                );
            }
            if let Some((a, b)) = pair {
                self.linear += 1;
                self.fact(
                    format!("fast{i}"),
                    format!(
                        "Certificate .kernel q{i} f{i} := certify valid{i} (by decide +kernel)"
                    ),
                );
                self.fact(
                    format!("pair{i}"),
                    format!("pair f{i} = ({a},{b}) := by decide +kernel"),
                );
            } else {
                self.fact(
                    format!("slow{i}"),
                    format!("classify .kernel (Lanes.plan q{i}) = none := by decide +kernel"),
                );
            }
            self.details
                .push(json!({"id":i,"nodes":code.len(),"positive":positive,"linear":pair}));
            p
        }

        fn compare(&mut self, plans: &[Plan], l: usize, r: usize) {
            let mut agent = Agent::open(None).unwrap();
            let left = graph(&mut agent, l, &plans[l]);
            let right = graph(&mut agent, r, &plans[r]);
            let got = request(
                &mut agent,
                json!({"call":"compare","ref":left,"args":[right],"take":1}),
            );
            let counter = [0, 1]
                .into_iter()
                .find(|&x| run(&plans[l], x).ok() != run(&plans[r], x).ok());
            let eq = counter.is_none();
            assert_eq!(
                got["data"],
                json!([{"equal":eq,"method":"two_points","counterexample":counter.map(|x| [x])}])
            );
            let observed = got["data"][0]["counterexample"][0].as_u64();
            assert_eq!(observed, counter);
            let result = observed.map_or_else(|| "none".into(), |x| format!("(some {x})"));
            let n = self.queries.len();
            self.fact(
                format!("decision{n}"),
                format!(
                    "Verified q{l} q{r} {result} := comparison ctx{l} ctx{r} (by decide +kernel)"
                ),
            );
            self.queries.push(json!([l, r, observed]));
            self.equal += usize::from(eq);
            self.mismatch += usize::from(!eq);
        }

        fn mutant(&mut self, plans: &[Plan], l: usize, r: usize, x: u64) {
            for v in [0, 1] {
                assert_eq!(run(&plans[l], v).ok(), run(&plans[r], v).ok());
            }
            assert!(!plans[l].positive_affine());
            let a = run(&plans[l], x).ok();
            let b = run(&plans[r], x).ok();
            assert_ne!(a, b);
            self.fact(format!("mutant{l}"), format!("compareAt (Zyme.invoke q{l}) (Zyme.invoke q{r}) = none ∧ Zyme.invoke q{l} (probe {x}) ≠ Zyme.invoke q{r} (probe {x}) ∧ Lanes.job q{l} (probe {x}) ≠ Lanes.job q{r} (probe {x}) := difference valid{l} valid{r} (by decide +kernel) (by decide +kernel)"));
            self.details[l]["difference"] = json!([r, x, a, b]);
            self.rejected += 1;
        }

        fn dead(&mut self) {
            assert!(matches!(
                Graph::checked(vec![Op(10, 0, 0), Op(32, 0, 0)], vec![[0, 0, 0]], &[], &[]),
                Err((23, 3))
            ));
            let elided = compile(&[10, 0, 4, 4, 32, 6, 48]).unwrap();
            assert_eq!(elided.graph.code.len(), 1);
            assert_eq!(run(&elided, u64::MAX), Ok(u64::MAX));
            self.rejected += 1;
        }

        fn scalar(&mut self, p: &Plan, i: usize) {
            let mut k = p.kernel().unwrap();
            let mut prepared = p.prepare().unwrap().bind(p);
            let pair = affine_probe(&k);
            let max = u64::MAX;
            let mut values = BTreeSet::from([
                0,
                1,
                2,
                3,
                7,
                31,
                max / 2,
                max / 2 + 1,
                max - 2,
                max - 1,
                max,
            ]);
            if let Some((a, b)) = pair {
                let end = (max - b) / a;
                values.extend([end.saturating_sub(1), end, end.saturating_add(1)]);
            }
            let mut args = vec![];
            let mut results = vec![];
            for x in values {
                let expected = run(p, x);
                assert_eq!(k.apply(&[x]).map(|s| s[0]), expected);
                assert_eq!(prepared.apply(&[x]).map(|s| s[0]), expected);
                self.scalar += 1;
                let y = match expected {
                    Ok(y) => (0, y),
                    Err((7, j)) => {
                        self.failed += 1;
                        (7, j as u64)
                    }
                    Err(e) => panic!("{e:?}"),
                };
                if x <= 2 || x == max {
                    args.push(x);
                    results.push(y);
                }
            }
            assert_eq!(k.apply(&[]), Err((25, 0)));
            if pair.is_some() {
                self.fact(format!("scalar{i}"),format!("direct q{i} {args:?} = {results:?} := scalar_rows fast{i} (by decide +kernel)"));
            } else {
                self.fact(
                    format!("scalar{i}"),
                    format!("direct q{i} {args:?} = {results:?} := by decide +kernel"),
                );
            }
            self.details[i]["receipts"] = json!(results);
        }

        fn batches(&mut self, p: &Plan, i: usize) {
            let mut k = p.kernel().unwrap();
            let mut rebound = p.prepare().unwrap().bind(p);
            let pair = affine_probe(&k);
            let mut cases = vec![
                (0, None),
                (1, None),
                (7, None),
                (8, None),
                (9, None),
                (17, None),
                (65, None),
                (129, None),
            ];
            for pos in [0, 1, 6, 7, 8, 9, 15, 16, 31, 32, 62, 63, 64, 65, 127, 128] {
                cases.push((129, Some(pos)));
            }
            let mut firsts = BTreeSet::new();
            for (j, (n, pos)) in cases.into_iter().enumerate() {
                let mut xs = vec![0; n];
                if let Some(idx) = pos {
                    xs[idx] = u64::MAX;
                } else if n > 0 {
                    let ceiling = pair.map_or(2, |(a, b)| ((u64::MAX - b) / a).min(19));
                    for (i, x) in xs.iter_mut().enumerate() {
                        *x = (i as u64 * 13 + 1) % (ceiling + 1);
                    }
                }
                let old = (0..n as u64).map(|x| 1007 + x).collect::<Vec<_>>();
                let mut expected = old.clone();
                let mut fault = None;
                for (r, &x) in xs.iter().enumerate() {
                    match run(p, x) {
                        Ok(y) => expected[r] = y,
                        Err((7, _)) => {
                            fault = Some(r);
                            break;
                        }
                        Err(e) => panic!("{e:?}"),
                    }
                }
                let mut output = old.clone();
                let mut again = old.clone();
                let status = fault.map_or(Ok(()), |r| Err((7, r)));
                assert_eq!(k.batch(&xs, &mut output), status);
                assert_eq!(rebound.batch(&xs, &mut again), status);
                assert_eq!(output, expected);
                assert_eq!(again, expected);
                self.batches += 1;
                self.rows += n;
                if let Some(index) = fault {
                    firsts.insert(index);
                    self.indices.insert(index);
                    self.first_faults += 1;
                }
                if pair.is_some()
                    && (n == 9
                        || (i == 4 && matches!(pos, Some(7 | 8 | 127 | 128)))
                        || (i == 1 && pos == Some(1)))
                {
                    let groups = xs.chunks_exact(8);
                    let tail = groups.remainder();
                    let full = groups.collect::<Vec<_>>();
                    let err = fault.map_or_else(|| "none".into(), |x| format!("some {x}"));
                    writeln!(
                        self.text,
                        "def t{i}_{j} : Trial := ⟨{full:?},{tail:?},{old:?},{output:?},{err}⟩"
                    )
                    .unwrap();
                    self.fact(
                        format!("batch{i}_{j}"),
                        format!(
                            "Recorded q{i} f{i} t{i}_{j} := record fast{i} (by decide +kernel)"
                        ),
                    );
                    self.trials += 1;
                }
            }
            assert_eq!(k.batch(&[1], &mut []), Err((25, 1)));
            let mut output = [919];
            let expected = run(p, 0);
            assert_eq!(
                k.batch(&[0], &mut output),
                expected.map(|_| ()).map_err(|(e, _)| (e, 0))
            );
            assert_eq!(output, [expected.unwrap_or(919)]);
            self.details[i]["first"] = json!(firsts);
        }

        fn conclude(mut self) -> Value {
            let dir = "proof/induction/affine";
            let manifest: Value =
                serde_json::from_str(&fs::read_to_string(format!("{dir}/scope.json")).unwrap())
                    .unwrap();
            let live = self.facts.len();
            let units = [
                "AffineForm",
                "AffineFold",
                "Consumed",
                "Classifier",
                "TwoPoints",
                "Fused",
                "Capture",
            ];
            assert_eq!(manifest["kernel"].as_object().unwrap().len(), units.len());
            for unit in units {
                let src = fs::read_to_string(format!("{dir}/{unit}.lean")).unwrap();
                let names = src
                    .lines()
                    .filter_map(|line| line.strip_prefix("theorem "))
                    .map(|line| line.split_ascii_whitespace().next().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(manifest["kernel"][unit], json!(names));
                for name in names {
                    assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                    assert!(self.facts.insert(name.into()));
                }
            }
            let audit = self
                .facts
                .iter()
                .map(|n| format!("``AffineDAG.{n}"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(self.text, "run_cmd Lanes.audit [{audit}]\nend AffineDAG").unwrap();
            fs::write(env::var_os("AFFINE_CASES").unwrap(), self.text).unwrap();
            assert_eq!(
                (self.details.len(), self.positive, self.linear),
                (21, 18, 12)
            );
            assert_eq!(
                (self.queries.len(), self.rejected, self.trials),
                (13, 3, 17)
            );
            assert_eq!(
                self.indices,
                BTreeSet::from([0, 1, 6, 7, 8, 9, 15, 16, 31, 32, 62, 63, 64, 65, 127, 128])
            );
            assert_eq!((self.equal, self.mismatch), (6, 7));
            assert_eq!((self.scalar, self.failed), (246, 130));
            assert_eq!(
                (self.batches, self.rows, self.first_faults),
                (504, 48_300, 339)
            );
            let receipts = self
                .details
                .iter()
                .map(|d| d["receipts"].as_array().unwrap().len())
                .sum::<usize>();
            assert_eq!(
                manifest["differential"]["sample_counts"],
                json!({
                    "packets":self.details.len(),"scalar_receipts":receipts,"comparisons":self.queries.len(),
                    "batch_traces":self.trials,"negative_controls":self.rejected
                })
            );
            assert_eq!(manifest["differential"]["fault_rows"], json!(self.indices));
            let mut out = json!({"v":1,"scope":"affine","kernel":{"theorems":self.facts.len(),"live":live,"packets":self.details.len(),"trials":self.trials,"counterexamples":self.rejected},
                "rust":{"two_points":self.positive,"linear":self.linear,"equal":self.equal,"different":self.mismatch,"scalars":self.scalar,"node_faults":self.failed,"batches":self.batches,"rows":self.rows,"row_faults":self.first_faults}});
            let key = env::args().nth(1).unwrap_or_default();
            if !key.is_empty() {
                let i = key.parse::<usize>().unwrap();
                let mut detail = self.details[i].clone();
                detail["compared"] = json!(
                    self.queries
                        .into_iter()
                        .filter(|v| v[0] == i || v[1] == i)
                        .collect::<Vec<_>>()
                );
                out["evidence"] = detail;
            }
            out
        }
    }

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
