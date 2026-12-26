#[derive(Default)]
struct Evidence {
    text: String,
    names: BTreeSet<String>,
    details: Vec<Value>,
    ops: BTreeSet<u8>,
    samples: usize,
    batches: usize,
    submitted: usize,
    faults: usize,
    retries: usize,
    reduced: usize,
    mutants: usize,
}

impl Evidence {
    fn fact(&mut self, name: String, decl: String) {
        assert!(self.names.insert(name.clone()));
        writeln!(self.text, "theorem {name} : {decl}").unwrap();
    }

    fn packet(&mut self, a: &mut Agent, job: Rows, n: usize) -> (Plan, Slots) {
        let i = self.details.len();
        let response = a.request(&json!([19, [1, 0, [], job]])).unwrap();
        let src: Vec<u8> = from_value(response[1].clone()).unwrap();
        let p = compile(&src).unwrap();
        let arity = p.arity();
        assert_eq!(response, json!([19, src, arity, [], 0, []]));
        let artifact = p.artifact();
        let dag = p.graph();
        assert_eq!(a.request(&json!([12, src])).unwrap(), json!([12, artifact]));
        assert_eq!(a.request(&json!([4, src])).unwrap(), json!([4, dag]));
        let code: Rows = from_value(artifact[2].clone()).unwrap();
        let roots: Rows = from_value(artifact[3].clone()).unwrap();
        let graph: Vec<Label> = from_value(dag[2].clone()).unwrap();
        let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
        assert_eq!(artifact, json!([4, [], code, roots, [], dag]));
        assert_eq!(dag, json!([1, 0, graph, sinks]));
        assert_eq!(p.graph.code.len(), n);
        assert!(arity > 1);
        let real = kernel::inspect(&p);
        let (slots, count) = &real;
        assert!(*count < n);
        let fixed = p.graph.code.iter().filter(|o| o.0 < 32).count();
        let mut repeats = 0;
        let mut above = 0;
        let mut late = 0;
        let mut first = false;
        for (k, &Op(o, x, y)) in p.graph.code.iter().enumerate() {
            let d = slots[k];
            if o < 32 {
                assert!((d as usize) < fixed);
                late += usize::from(first);
            } else {
                self.ops.insert(o);
                first = true;
                let l = slots[x as usize];
                let r = slots[y as usize];
                assert!(d as usize >= fixed && l != d && r != d);
                assert_eq!(x == u64::from(y), l == r);
                repeats += usize::from(l == r);
                above += usize::from(l > d || r > d);
            }
        }
        assert!(above > 0);
        assert_eq!(late > 0, arity == 3);
        assert_eq!(repeats > 0, i == 2);
        writeln!(self.text,"def p{i} : Zyme.Packet := ⟨{job:?},{src:?},{arity},{code:?},{roots:?},{graph:?},{sinks:?}⟩").unwrap();
        writeln!(self.text, "def img{i} : Image := {}", image(&p, &real)).unwrap();
        self.fact(format!("verified{i}"),format!("Certificate p{i} img{i} := certify (by decide +kernel) (by decide +kernel) (by decide +kernel)"));
        let mut detail = json!({"id":i,"nodes":n,"fixed":fixed,"count":count,"slots":slots,"kernel_count":if n<32 {n} else {*count},"shared_input":repeats,"high_reads":above,"late_fixed":late});
        if n >= 32 {
            self.reduced += n - count;
        }
        let mutant = match i {
            1 => Some(unpinned::run(&p)),
            2 => Some(double::run(&p)),
            _ => None,
        };
        if let Some(other) = mutant {
            let x = [17, 3];
            let good = reference(&p, &x).unwrap();
            assert_eq!(evaluate(&p, &real, &x).unwrap(), good);
            let bad = evaluate(&p, &other, &x).unwrap();
            assert_ne!(bad, good);
            writeln!(self.text, "def wrong{i} : Image := {}", image(&p, &other)).unwrap();
            self.fact(format!("difference{i}"),format!("bad wrong{i} {x:?} = some {bad:?} ∧ bad img{i} {x:?} = some {good:?} := by decide +kernel"));
            self.fact(format!("reject{i}"),format!("wrong{i} ≠ layout (Lanes.plan p{i}) ∧ scalar wrong{i} (fun _ => 0) (Lanes.lookup {x:?}) ≠ Zyme.invoke p{i} (Lanes.lookup {x:?}) := distinguish verified{i} difference{i}.2 (by rw [difference{i}.1]; decide +kernel)"));
            self.mutants += 1;
            detail["mutant"] = json!([x, good, bad]);
        }
        self.details.push(detail);
        (p, real)
    }

    fn sample(&mut self, xs: &[Vec<u64>], old: &[u64], actual: &[u64], fault: Option<usize>) {
        let i = self.details.len() - 1;
        let j = self.samples;
        let parts = xs.chunks_exact(64);
        let tail = parts.remainder();
        let blocks = parts.collect::<Vec<_>>();
        let err = fault.map_or_else(|| "none".into(), |k| format!("some {k}"));
        writeln!(
            self.text,
            "def s{j} : Lanes.Sample := ⟨{blocks:?},{tail:?},{old:?},{actual:?},{err}⟩"
        )
        .unwrap();
        self.fact(format!("observed{j}"),format!("∀ b wide, Lanes.answer s{j} (batch img{i} b wide 0 (s{j}.groups.map Lanes.load) (s{j}.tail.map Lanes.lookup)) := observe verified{i} (by decide +kernel)"));
        self.samples += 1;
    }

    fn compare(
        &mut self,
        p: &Plan,
        layout: &Slots,
        pair: &mut (Kernel<'_>, kernel::Prepared),
        xs: &[Vec<u64>],
        fault: Option<usize>,
        record: bool,
    ) {
        let (k, ready) = pair;
        let mut bound = ready.bind(p);
        let width = k.width();
        assert_eq!(bound.width(), width);
        let input = xs.iter().flatten().copied().collect::<Vec<_>>();
        let old = (0..xs.len() * width)
            .map(|j| u64::MAX - j as u64)
            .collect::<Vec<_>>();
        let mut want = old.clone();
        let mut actual = old.clone();
        let mut first = None;
        for (j, row) in xs.iter().enumerate() {
            let expected = reference(p, row);
            assert_eq!(evaluate(p, layout, row), expected);
            assert_eq!(k.apply(row).map(<[u64]>::to_vec), expected);
            assert_eq!(bound.apply(row).map(<[u64]>::to_vec), expected);
            match expected {
                Ok(ys) => want[j * width..(j + 1) * width].copy_from_slice(&ys),
                Err((code, _)) => {
                    assert_eq!(code, 7);
                    first = Some(j);
                    break;
                }
            }
        }
        assert_eq!(first, fault);
        assert_eq!(
            k.batch(&input, &mut actual),
            fault.map_or(Ok(()), |j| Err((7, j)))
        );
        assert_eq!(actual, want);
        let mut rebound = old.clone();
        assert_eq!(
            ready.bind(p).batch(&input, &mut rebound),
            fault.map_or(Ok(()), |j| Err((7, j)))
        );
        assert_eq!(rebound, actual);
        if record {
            self.sample(xs, &old, &actual, fault);
        }
        self.batches += 1;
        self.submitted += xs.len();
        self.faults += usize::from(fault.is_some());
    }

    fn finish(mut self) -> Value {
        assert_eq!(self.ops, (32..=46).collect());
        assert_eq!(self.mutants, 2);
        assert_eq!(self.faults, self.retries);
        let here = "proof/induction/reuse";
        let scope: Value =
            serde_json::from_str(&fs::read_to_string(format!("{here}/scope.json")).unwrap())
                .unwrap();
        let live = self.names.len();
        let units = [
            "Pool",
            "Assign",
            "FirstPass",
            "Registers",
            "BankProof",
            "PackedPlan",
        ];
        assert_eq!(scope["kernel"].as_object().unwrap().len(), units.len());
        for unit in units {
            let expected = &scope["kernel"][unit];
            let src = fs::read_to_string(format!("{here}/{unit}.lean")).unwrap();
            let names = src
                .lines()
                .filter_map(|s| s.strip_prefix("theorem "))
                .map(|s| s.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(json!(names), *expected);
            for n in names {
                assert!(n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                assert!(self.names.insert(n.into()));
            }
        }
        let names = self
            .names
            .iter()
            .map(|n| format!("``Reuse.{n}"))
            .collect::<Vec<_>>();
        writeln!(
            self.text,
            "run_cmd Lanes.audit [{}]\nend Reuse",
            names.join(",")
        )
        .unwrap();
        fs::write(env::var_os("REUSE_CASES").unwrap(), self.text).unwrap();
        let mut report = json!({"v":1,"scope":"reuse","kernel":{"theorems":names.len(),"live":live,"layouts":self.details.len(),"samples":self.samples,"mutants":self.mutants},
                "rust":{"batches":self.batches,"bound_batches":self.batches,"rows":self.submitted,"faults":self.faults,"retries":self.retries,"slots_saved":self.reduced,"operations":self.ops.len()}});
        let select = env::args().nth(1).unwrap_or_default();
        if !select.is_empty() {
            let id: usize = select.parse().unwrap();
            report["evidence"] = self.details.get(id).cloned().unwrap_or(Value::Null);
        }
        report
    }
}
