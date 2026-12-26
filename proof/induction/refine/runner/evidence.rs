struct Evidence {
    lean: String,
    names: BTreeSet<String>,
    packets: usize,
    traces: usize,
    rounds: Vec<usize>,
    regression: Vec<Value>,
}

impl Evidence {
    fn open() -> Self {
        Self {
            lean: "import Window\n\nnamespace Refine\n\n".into(),
            names: BTreeSet::new(),
            packets: 0,
            traces: 0,
            rounds: Vec::new(),
            regression: Vec::new(),
        }
    }

    fn fact(&mut self, name: &str, line: &str) {
        assert!(self.names.insert(name.into()));
        self.lean.push_str(&format!("theorem {name} : {line}\n"));
    }

    fn finish(mut self) -> Value {
        let here = "proof/induction/refine";
        let scope: Value =
            serde_json::from_str(&fs::read_to_string(format!("{here}/scope.json")).unwrap())
                .unwrap();
        let live = self.names.len();
        for (unit, names) in scope["kernel"].as_object().unwrap() {
            let text = fs::read_to_string(format!("{here}/{unit}.lean")).unwrap();
            let found: Vec<_> = text
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|s| s.split_ascii_whitespace().next().unwrap())
                .collect();
            assert_eq!(json!(found), *names);
            for name in found {
                assert!(
                    name.chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                );
                assert!(self.names.insert(name.into()));
            }
        }
        let names = self
            .names
            .iter()
            .map(|n| format!("``{n}"))
            .collect::<Vec<_>>();
        self.lean.push_str(&format!(
            "run_cmd inspectProofs [{}]\nend Refine\n",
            names.join(",")
        ));
        fs::write(env::var_os("REFINE_CASES").unwrap(), self.lean).unwrap();
        json!({"theorems":names.len(),"live":live,"packets":self.packets,"traces":self.traces})
    }
}

type Label = (u64, u64, u64, u64, u64, Vec<u64>);

impl Evidence {
    fn packet(&mut self, agent: &mut Channel, id: u64, train: &Value, checks: &Value) -> usize {
        let n = self.packets;
        self.packets += 1;
        let arity = list(&train[0][0]).len();
        agent.stored(json!({"call":"examples","ref":id}), list(train));
        let ops = (32u8..=46).collect::<Vec<_>>();
        let inferred = agent.ask(json!([24, train, [0, 1, 2], ops, 8192]));
        assert_eq!(inferred[0], 24);
        let def = &inferred[2];
        let tag = if train[0][1].is_boolean() { 4 } else { 1 };
        let examples = list(train)
            .iter()
            .map(|x| json!([x[0], [], x[1]]))
            .collect::<Vec<_>>();
        assert_eq!(
            *def,
            json!([1, vec![1; arity], tag, 0, [], def[5], examples])
        );
        let mut job = (0..arity).map(|i| vec![10, i as u64]).collect::<Vec<_>>();
        job.extend(from_value::<Vec<Vec<u64>>>(def[5].clone()).unwrap());
        job.push(vec![if tag == 4 { 54 } else { 48 }, (job.len() - 1) as u64]);
        let compiled = agent.ask(json!([19, [1, 0, [], job]]));
        let src: Vec<u8> = from_value(compiled[1].clone()).unwrap();
        assert_eq!(compiled, json!([19, src, arity, [], 0, []]));
        let artifact = agent.ask(json!([12, src]));
        let code: Vec<Vec<u64>> = from_value(artifact[1][2].clone()).unwrap();
        let roots: Vec<Vec<u64>> = from_value(artifact[1][3].clone()).unwrap();
        let dag = &artifact[1][5];
        assert_eq!(artifact, json!([12, [4, [], code, roots, [], dag]]));
        assert_eq!(agent.ask(json!([4, src])), json!([4, dag]));
        let labels: Vec<Label> = from_value(dag[2].clone()).unwrap();
        let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
        assert_eq!(*dag, json!([1, 0, labels, sinks]));
        agent.stored(json!({"call":"graph","ref":id}), list(&dag[2]));
        let mut args = vec![];
        let mut words = vec![];
        let mut seen = vec![];
        let mut fault = None;
        for (i, x) in list(train).iter().chain(list(checks)).enumerate() {
            args.push(x[0].clone());
            let trace = agent.ask(json!([34, src, x[0], []]));
            assert_eq!(trace[0], 34);
            assert_eq!(trace[1], *dag);
            self.traces += 1;
            let got = if trace[3][0] == -1 {
                assert_eq!(trace[3][1], 7);
                fault.get_or_insert(i);
                Value::Null
            } else {
                let v = &trace[3][1][0][1];
                assert_eq!(trace[3], json!([1, [[if tag == 4 { 5 } else { 0 }, v]]]));
                let word = if tag == 4 {
                    u64::from(v.as_bool().unwrap())
                } else {
                    number(v)
                };
                words.push(json!([word]));
                v.clone()
            };
            if i < list(train).len() {
                assert_eq!(got, x[1]);
            } else if i == list(train).len() && self.rounds.is_empty() {
                self.regression.push(json!([x[0][0], got]));
            }
            seen.push(observed(&got));
        }
        let run = json!({"call":"run","ref":id,"args":args});
        if let Some(at) = fault {
            agent.fault(run, "arithmetic", at);
        } else {
            agent.stored(run, &words);
        }
        self.lean.push_str(&format!(
            "def p{n} : Zyme.Packet := ⟨{job:?},{src:?},{arity},{code:?},{roots:?},{labels:?},{sinks:?}⟩\ndef h{n} : Tests := {}\ndef x{n} : Tests := {}\nabbrev s{n} := stage p{n} h{n}\n",tests(train),tests(checks)));
        self.fact(
            &format!("v{n}"),
            &format!("Verified p{n} h{n} := verified (by decide +kernel)"),
        );
        self.fact(
            &format!("trace{n}"),
            &format!(
                "(h{n} ++ x{n}).map (fun x => s{n}.model.eval x.args) = [{}] := by decide +kernel",
                seen.join(",")
            ),
        );
        n
    }

    fn repairs(
        &mut self,
        agent: &mut Channel,
        mut train: Value,
        checks: Value,
        misses: &[(usize, Value)],
    ) {
        let mut id = agent.build(json!({"call":"learn","args":train}), &train);
        let start = self.packets;
        for k in 0..=misses.len() {
            let n = self.packet(agent, id, &train, &checks);
            if k > 0 {
                let prev = n - 1;
                self.fact(
                    &format!("advance{prev}"),
                    &format!("Advance s{prev} x{start} s{n} := update v{prev} v{n} report{prev}"),
                );
            }
            match misses.get(k) {
                Some((i, got)) => {
                    let r = agent.report(id, &checks, Some((*i, got)), true);
                    let old = id;
                    let mut next = train.clone();
                    next.as_array_mut().unwrap().push(checks[*i].clone());
                    self.fact(
                        &format!("report{n}"),
                        &format!(
                            "review s{n} x{start} = .miss {i} {} (some {}) := by decide +kernel",
                            observed(got),
                            tests(&next)
                        ),
                    );
                    id = agent.build(r["data"][0]["next"].clone(), &next);
                    agent.stored(json!({"call":"examples","ref":old}), list(&train));
                    train = next;
                }
                None => {
                    agent.report(id, &checks, None, false);
                    self.rounds.push(n - start);
                    self.fact(
                        &format!("report{n}"),
                        &format!(
                            "review s{n} x{start} = .pass {} := by decide +kernel",
                            list(&checks).len()
                        ),
                    );
                    self.fact(&format!("holdout{start}"),&format!("Agrees s{n}.model x{start} := recheck (s := s{n}) (xs := x{start}) report{n}"));
                    let path = (start..n)
                        .rev()
                        .fold(format!("(.stop v{n}.ready)"), |rest, a| {
                            format!("(.more advance{a} {rest})")
                        });
                    self.fact(
                        &format!("path{start}"),
                        &format!("Steps s{start} (List.replicate {k} x{start}) s{n} := {path}"),
                    );
                    self.fact(&format!("closed{start}"),&format!("review s{n} x{start} = .pass x{start}.length := complete path{start} (by decide +kernel) (by decide +kernel) (by decide +kernel)"));
                    self.fact(&format!("kept{start}"),&format!("∀ x ∈ h{start}, answer (Zyme.invoke p{n} (inputs x.args)) = some x.expected ∧ answer (job p{start} (inputs x.args)) = answer (Zyme.invoke p{n} (inputs x.args)) := chain_code v{start} v{n} path{start}"));
                }
            }
        }
    }
}
