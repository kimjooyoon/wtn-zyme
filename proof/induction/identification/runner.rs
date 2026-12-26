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

    struct Stage {
        id: u64,
        num: usize,
        positive: bool,
        results: Vec<crate::R<u64>>,
        detail: Value,
    }

    #[derive(Default)]
    struct Evidence {
        text: String,
        facts: BTreeSet<String>,
        details: Vec<Value>,
        samples: Vec<u64>,
        packets: usize,
        learned: usize,
        positive: usize,
        affine: usize,
        recovered: usize,
        steps: usize,
        exits: usize,
        scalars: usize,
        failed: usize,
        comparisons: usize,
        locations: usize,
    }

    impl Evidence {
        fn fact(&mut self, name: String, statement: String) {
            assert!(self.facts.insert(name.clone()));
            writeln!(self.text, "theorem {name} : {statement}").unwrap();
        }

        fn stage(
            &mut self,
            agent: &mut Agent,
            train: &[Row],
            mut request_body: Value,
            body: Option<Nodes>,
        ) -> Stage {
            let i = self.packets;
            self.packets += 1;
            let stored = body.is_none();
            self.learned += usize::from(stored);
            request_body["take"] = json!(0);
            let card = request(agent, request_body);
            let id = card["ref"].as_u64().unwrap();
            let bytes = SOURCE.lock().unwrap().take().unwrap();
            let (p, history) = agent.identified(id);
            assert_eq!(json!(history), if stored { wire(train) } else { json!([]) });
            assert_eq!(p.arity(), 1);
            let image = p.artifact();
            let dag = p.graph();
            let positive = p.positive_affine();
            self.positive += usize::from(positive);
            let mut kernel = p.kernel().unwrap();
            let mut rebound = p.prepare().unwrap().bind(p);
            let linear = coefficients(&kernel);
            assert_eq!(linear, coefficients(&rebound));
            self.affine += usize::from(linear.is_some());
            let results = self
                .samples
                .iter()
                .map(|&x| {
                    let expected = eval(p, x);
                    assert_eq!(kernel.apply(&[x]).map(|s| s[0]), expected);
                    assert_eq!(rebound.apply(&[x]).map(|s| s[0]), expected);
                    assert!(matches!(expected, Ok(_) | Err((7, _))));
                    expected
                })
                .collect::<Vec<_>>();
            self.scalars += results.len();
            self.failed += results.iter().filter(|y| y.is_err()).count();
            for &[x, y] in train {
                assert_eq!(eval(p, x), Ok(y));
            }
            assert_eq!(compile(&bytes).unwrap().artifact(), image);
            let mut job = body.unwrap_or_else(|| learned(agent, train));
            job.push(vec![48, job.len() as u64 - 1]);
            let recompiled = agent.request(&json!([19, [1, 0, [], job]])).unwrap();
            assert_eq!(recompiled, json!([19, bytes, 1, [], 0, []]));
            assert_eq!(
                agent.request(&json!([12, bytes])).unwrap(),
                json!([12, image])
            );
            assert_eq!(agent.request(&json!([4, bytes])).unwrap(), json!([4, dag]));
            assert_eq!(
                request(agent, json!({"call":"graph","ref":id}))["data"],
                dag[2]
            );
            let pass = request(agent, json!({"call":"check","ref":id,"args":wire(train)}));
            assert_eq!(pass["data"], json!([{"ok":true,"n":train.len()}]));
            let code: Nodes = from_value(image[2].clone()).unwrap();
            let roots: Nodes = from_value(image[3].clone()).unwrap();
            let labels: Vec<Label> = from_value(dag[2].clone()).unwrap();
            let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
            assert_eq!(image, json!([4, [], code, roots, [], dag]));
            assert_eq!(dag, json!([1, 0, labels, sinks]));
            let fit = derive(train);
            let rich = train.iter().any(|e| e[0] != train[0][0]);
            if positive && rich {
                assert!(fit.is_some());
                assert_eq!(linear, fit.filter(|_| code.len() >= 2));
                self.recovered += 1;
            }
            writeln!(self.text,"def q{i} : Zyme.Packet := ⟨{job:?},{bytes:?},1,{code:?},{roots:?},{labels:?},{sinks:?}⟩").unwrap();
            writeln!(self.text, "def h{i} : Refine.Tests := {}", examples(train)).unwrap();
            self.fact(
                format!("valid{i}"),
                format!("Refine.certify q{i} h{i} = true := by decide +kernel"),
            );
            writeln!(self.text, "def c{i} : Candidate := ⟨q{i},h{i},valid{i}⟩").unwrap();
            self.fact(
                format!("shape{i}"),
                format!("c{i}.positive = {positive} := by decide +kernel"),
            );
            self.fact(
                format!("train{i}"),
                format!(
                    "Refine.review c{i}.stage h{i} = .pass {} := by decide +kernel",
                    train.len()
                ),
            );
            let answer =
                fit.map_or_else(|| "none".into(), |(a, b)| format!("some ⟨{a},{b},false⟩"));
            self.fact(
                format!("solve{i}"),
                format!("solve h{i} = {answer} := by decide +kernel"),
            );
            let target = linear.map_or_else(|| "none".into(), |(a, b)| format!("some ({a},{b})"));
            let proof = if positive && rich {
                format!("observed shape{i} (by decide +kernel) (by decide +kernel)")
            } else {
                "by decide +kernel".into()
            };
            self.fact(
                format!("kernel{i}"),
                format!("coefficients c{i} = {target} := {proof}"),
            );
            let got = results
                .iter()
                .map(|v| observed(v.ok()))
                .collect::<Vec<_>>()
                .join(",");
            self.fact(format!("outputs{i}"),format!("outputs (Zyme.invoke q{i}) probes = [{got}] ∧ outputs (Refine.job q{i}) probes = [{got}] := observations (c := c{i}) (by decide +kernel)"));
            let detail = json!({"candidate":i,"positive":positive,"kernel":linear,"fit":fit,"graph":dag,"outputs":results.iter().map(|v|v.ok()).collect::<Vec<_>>()});
            Stage {
                id,
                num: i,
                positive,
                results,
                detail,
            }
        }

        fn chain(&mut self, spec: &Value) {
            let case = self.details.len();
            let start = self.packets;
            let mut agent = Agent::open(None).unwrap();
            let mut train: Vec<Row> = from_value(spec["train"].clone()).unwrap();
            let tests: Vec<Row> = from_value(spec["tests"].clone()).unwrap();
            let shape: Vec<bool> = from_value(spec["positive"].clone()).unwrap();
            let positions: Vec<usize> = from_value(spec["first"].clone()).unwrap();
            let mut action = json!({"call":"learn","args":wire(&train)});
            let mut trace = Vec::new();
            writeln!(
                self.text,
                "def review{case} : Refine.Tests := {}",
                examples(&tests)
            )
            .unwrap();
            assert_eq!(shape.len(), positions.len() + 1);
            for (k, &positive) in shape.iter().enumerate() {
                let stage = self.stage(&mut agent, &train, action.take(), None);
                let i = stage.num;
                assert_eq!(stage.positive, positive);
                if k > 0 {
                    let prev = i - 1;
                    self.fact(format!("step{prev}"),format!("Refine.Advance c{prev}.stage review{case} c{i}.stage := Refine.update (Refine.verified c{prev}.validated) (Refine.verified c{i}.validated) report{prev}"));
                    self.steps += 1;
                }
                let reply = request(
                    &mut agent,
                    json!({"call":"check","ref":stage.id,"args":wire(&tests)}),
                );
                let mut row = stage.detail;
                let result = if let Some(&at) = positions.get(k) {
                    let got = eval(agent.identified(stage.id).0, tests[at][0]).ok();
                    action = json!({"call":"improve","ref":reply["ref"]});
                    assert_eq!(
                        reply["data"],
                        json!([{"ok":false,"at":at,"got":got,"next":action}])
                    );
                    row["report"] = json!([at, got]);
                    train.push(tests[at]);
                    format!(".miss {at} {} (some {})", observed(got), examples(&train))
                } else {
                    assert_eq!(reply["data"], json!([{"ok":true,"n":tests.len()}]));
                    row["report"] = json!([null, null]);
                    format!(".pass {}", tests.len())
                };
                self.fact(
                    format!("report{i}"),
                    format!(
                        "Refine.review c{i}.stage review{case} = {result} := by decide +kernel"
                    ),
                );
                trace.push(row);
            }
            let end = self.packets - 1;
            let later = (start..end)
                .rev()
                .fold(format!("(.stop c{end})"), |tail, p| {
                    format!("(.more step{p} {tail})")
                });
            let tail = (start + 1..=end)
                .map(|j| format!("c{j}"))
                .collect::<Vec<_>>()
                .join(",");
            self.fact(
                format!("path{case}"),
                format!("Path c{start} [{tail}] := {later}"),
            );
            let count = format!("[c{start},{tail}].countP Candidate.positive");
            self.fact(
                format!("bound{case}"),
                format!("{count} ≤ 2 := at_most_two path{case}"),
            );
            let a = start + shape.iter().rposition(|p| *p).unwrap();
            assert!(a < end);
            if a > start {
                self.fact(
                    format!("tight{case}"),
                    format!("{count} = 2 := by decide +kernel"),
                );
                self.fact(format!("initial{case}"),format!("c{start}.positive = true ∧ ∀ x ∈ c{start}.history, ∀ y ∈ c{start}.history, x.args = y.args := second_requires_duplicates path{case} tight{case}"));
            } else {
                self.fact(
                    format!("strong{case}"),
                    format!("{count} ≤ 1 := at_most_one path{case} (by decide +kernel)"),
                );
            }
            let rest = (a + 1..end)
                .rev()
                .fold(format!("(.stop (trained c{end}))"), |tail, p| {
                    format!("(.more step{p} {tail})")
                });
            let rounds = vec![format!("review{case}"); end - a - 1].join(",");
            self.fact(
                format!("later{case}"),
                format!(
                    "Refine.Steps c{}.stage [{rounds}] c{end}.stage := {rest}",
                    a + 1
                ),
            );
            self.fact(format!("exit{case}"),format!("c{end}.positive = false ∧ solve c{end}.history = none ∧ ∃ e ∈ review{case}, ¬Refine.Fits c{a}.stage.model e ∧ Refine.Fits c{end}.stage.model e := forced_exit (d := c{end}) shape{a} (by decide +kernel) step{a} later{case}"));
            self.exits += 1;
            self.details
                .push(json!({"id":case,"spec":spec,"stages":trace}));
        }

        fn pair(&mut self, spec: &Value) {
            let case = self.details.len();
            let mut agent = Agent::open(None).unwrap();
            let train: Vec<Row> = from_value(spec["train"].clone()).unwrap();
            let kind = spec["kind"].as_u64().unwrap();
            let [left, right] = ["left", "right"].map(|s| {
                let body: Nodes = from_value(spec[s].clone()).unwrap();
                self.stage(&mut agent, &train, compile_request(&body), Some(body))
            });
            let (l, r) = (left.num, right.num);
            let delta = left
                .results
                .iter()
                .zip(&right.results)
                .position(|(a, b)| a.ok() != b.ok())
                .map(|p| self.samples[p]);
            assert_eq!(
                delta,
                match kind {
                    0 => None,
                    1 => Some(1),
                    2 => Some(2),
                    _ => unreachable!(),
                }
            );
            assert_eq!((left.positive, right.positive), (kind != 2, true));
            let mut detail = json!({"id":case,"spec":spec,"stages":[left.detail,right.detail],"difference":delta});
            if left.positive && right.positive {
                let reply = request(
                    &mut agent,
                    json!({"call":"compare","ref":left.id,"args":[right.id]}),
                );
                assert_eq!(
                    reply["data"],
                    json!([{"equal":delta.is_none(),"method":"two_points","counterexample":delta.map(|x| [x])}])
                );
                self.comparisons += 1;
            }
            if let Some(x) = delta {
                self.fact(format!("separate{case}"),format!("¬ Equivalent c{l} c{r} ∧ Zyme.invoke c{l}.packet (Refine.inputs [{x}]) ≠ Zyme.invoke c{r}.packet (Refine.inputs [{x}]) := separation (x := {x}) (by decide +kernel)"));
                if kind == 1 {
                    self.fact(format!("zero{case}"),format!("∀ a ∈ c{l}.history, a.args = [0] := duplicates_only shape{l} (by decide +kernel) kernel{l}"));
                    self.fact(
                        format!("compare{case}"),
                        format!("AffineDAG.observed q{l} q{r} = some {x} := by decide +kernel"),
                    );
                } else {
                    self.fact(
                        format!("blind{case}"),
                        format!("AffineDAG.observed q{l} q{r} = none := by decide +kernel"),
                    );
                }
            } else {
                self.fact(format!("same{case}"),format!("Equivalent c{l} c{r} := (substitutable shape{l} shape{r} (by decide +kernel) rfl).1"));
                let distinct = self
                    .samples
                    .iter()
                    .zip(left.results.iter().zip(&right.results))
                    .find_map(|(&x, (&a, &b))| match (a, b) {
                        (Err((7, i)), Err((7, j))) if i != j => Some((x, i, j)),
                        _ => None,
                    });
                detail["location"] = json!(distinct);
                if let Some((x, i, j)) = distinct {
                    self.fact(format!("location{case}"),format!("AffineDAG.slow q{l} {x} ≠ AffineDAG.slow q{r} {x} ∧ Zyme.invoke q{l} (AffineDAG.probe {x}) = none ∧ Zyme.invoke q{r} (AffineDAG.probe {x}) = none := hidden_location (x := {x}) (i := {i}) (j := {j}) same{case} rfl rfl (by decide +kernel)"));
                    self.locations += 1;
                }
            }
            self.details.push(detail);
        }

        fn conclude(mut self, dir: &str, manifest: &Value) -> Value {
            let live = self.facts.len();
            let units = [
                "Interpolation",
                "Eligibility",
                "Identification",
                "Exclusion",
                "Trials",
            ];
            assert_eq!(manifest["kernel"].as_object().unwrap().len(), units.len());
            for unit in units {
                let src = fs::read_to_string(format!("{dir}/{unit}.lean")).unwrap();
                let names = src
                    .lines()
                    .filter_map(|l| l.strip_prefix("theorem "))
                    .map(|l| l.split_ascii_whitespace().next().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(manifest["kernel"][unit], json!(names));
                for n in names {
                    assert!(n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                    assert!(self.facts.insert(n.into()));
                }
            }
            let audit = self
                .facts
                .iter()
                .map(|n| format!("``Identification.{n}"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                self.text,
                "run_cmd Lanes.audit [{audit}]\nend Identification"
            )
            .unwrap();
            fs::write(env::var_os("IDENTIFY_CASES").unwrap(), self.text).unwrap();
            assert!(SOURCE.lock().unwrap().is_none());
            assert_eq!(
                manifest["evidence"]["range"],
                json!([0, self.details.len() - 1])
            );
            let mut result = json!({"v":1,"scope":"identification",
                "kernel":{"theorems":self.facts.len(),"live":live,"packets":self.packets,"steps":self.steps,"exits":self.exits},
                "rust":{"learned":self.learned,"positive":self.positive,"linear":self.affine,"recovered":self.recovered,"scalars":self.scalars,"node_faults":self.failed,"comparisons":self.comparisons,"location_pairs":self.locations}});
            assert_eq!(
                manifest["differential"]["coverage"],
                json!({"kernel":result["kernel"],"rust":result["rust"]})
            );
            let key = env::args().nth(1).unwrap_or_default();
            if !key.is_empty() {
                let index = key.parse::<usize>().unwrap();
                result["evidence"] = self.details[index].take();
                result["evidence"]["probes"] = json!(self.samples);
            }
            result
        }
    }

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
