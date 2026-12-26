struct Evidence {
    text: String,
    proofs: BTreeSet<String>,
    accepted: usize,
    rejected: usize,
}

impl Evidence {
    fn open() -> Self {
        Self {
            text: "import Witness\nimport LiveRefine\n\nnamespace Portable\nopen Octets Refine\n"
                .into(),
            proofs: BTreeSet::new(),
            accepted: 0,
            rejected: 0,
        }
    }

    fn fact(&mut self, name: String, declaration: String) {
        assert!(self.proofs.insert(name.clone()));
        self.text
            .push_str(&format!("theorem {name} : {declaration}\n"));
    }

    fn record(&mut self, bytes: &[u8], input: &[u8], out: &Answer) -> usize {
        let i = self.accepted;
        self.accepted += 1;
        let body = &bytes[..bytes.len() - 32];
        let reply = match out {
            Ok(data) => format!(".inr {data:?}"),
            Err((code, at)) => format!(".inl ({code},{at})"),
        };
        self.text.push_str(&format!("def body{i} : Bytes := {body:?}\nabbrev g{i} := sample body{i}\ndef args{i} : Bytes := {input:?}\ndef reply{i} : Reply := {reply}\n"));
        self.fact(
            format!("saved{i}"),
            format!("Captured body{i} g{i} := capture (by decide +kernel)"),
        );
        self.fact(format!("run{i}"),format!("batch g{i}.eval (Zyme.arity g{i}.nodes) g{i}.code.length args{i} = reply{i} := by decide +kernel"));
        i
    }

    fn connect(&mut self, i: usize, checks: usize, report: &Value) {
        let expected = if report["ok"] == true {
            format!(".pass {}", number(&report["n"]))
        } else {
            let got = match &report["got"] {
                Value::Null => "none".into(),
                Value::Bool(b) => format!("(some (.bit {b}))"),
                n => format!("(some (.num {}))", number(n)),
            };
            format!(".miss {} {got} none", number(&report["at"]))
        };
        self.fact(
            format!("link{i}"),
            format!("Linked p{i} g{i} := link (by decide +kernel)"),
        );
        self.fact(
            format!("portable{i}"),
            format!("Transport p{i} body{i} h{i} := portable saved{i} link{i} v{i}"),
        );
        self.fact(format!("checked{i}"),format!("batch (job p{i}) p{i}.arity g{i}.code.length args{i} = reply{i} ∧ batch (Zyme.invoke p{i}) p{i}.arity g{i}.code.length args{i} = reply{i} := observed link{i} run{i}"));
        self.fact(
            format!("after{i}"),
            format!("review g{i}.stage x{checks} = {expected} := by decide +kernel"),
        );
    }

    fn invalid(&mut self, data: &[u8]) {
        let j = self.rejected;
        self.rejected += 1;
        self.fact(format!("invalid{j}"),format!("∀ d : Digest, restore d (appendDigest d {data:?}) = none := rejected (by decide +kernel)"));
    }

    fn finish(mut self) -> Value {
        let here = "proof/induction/image";
        let spec: Value =
            serde_json::from_str(&fs::read_to_string(format!("{here}/scope.json")).unwrap())
                .unwrap();
        let live = self.proofs.len();
        for (unit, expected) in spec["kernel"].as_object().unwrap() {
            let source = fs::read_to_string(format!("{here}/{unit}.lean")).unwrap();
            let names = source
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|line| line.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(json!(names), *expected);
            for name in names {
                assert!(
                    name.chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                );
                assert!(self.proofs.insert(name.into()));
            }
        }
        let names = self
            .proofs
            .iter()
            .map(|n| format!("``Portable.{n}"))
            .collect::<Vec<_>>();
        self.text.push_str(&format!(
            "run_cmd Refine.inspectProofs [{}]\nend Portable\n",
            names.join(",")
        ));
        fs::write(env::var_os("IMAGE_CASES").unwrap(), self.text).unwrap();
        json!({"theorems":names.len(),"live":live,"batch_graphs":self.accepted,"wide_graphs":[258],"rejected":self.rejected})
    }
}

fn learned(
    a: &mut Agent,
    b: &mut Agent,
    e: &mut Evidence,
    seed: Value,
    checks: Value,
    rounds: usize,
) {
    let start = e.accepted;
    let mut q = json!({"call":"learn","args":seed});
    let mut history = seed;
    let probe = checks
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r[0].as_array().unwrap().iter().map(number))
        .collect::<Vec<_>>();
    let input = words(&probe);
    for step in 0..=rounds {
        let original = a.tool(q.take());
        let id = u32::try_from(number(&original["ref"])).unwrap();
        assert_eq!(
            original["data"][0]["examples"],
            history.as_array().unwrap().len()
        );
        let img = a.export(id, 0);
        let local = a.chunks(id, &img);
        let other = b.load(&img, [1, 2, 4][step % 3]);
        let actual = b.run(other, &input, 1, 1);
        assert_eq!(actual, a.run(id, &input, 2, 2));
        assert_eq!(actual, a.run(local, &input, 4, 4));
        let mut old = a.tool(json!({"call":"check","ref":id,"args":checks}))["data"][0].take();
        let here = a.tool(json!({"call":"check","ref":local,"args":checks}));
        let there = b.tool(json!({"call":"check","ref":other,"args":checks}));
        let after = &there["data"][0];
        assert_eq!(after, &here["data"][0]);
        q = old
            .as_object_mut()
            .unwrap()
            .remove("next")
            .unwrap_or(Value::Null);
        assert_eq!(&old, after);
        assert!(after.get("next").is_none());
        let expect = after["ok"] == false && history.as_array().unwrap().len() < 16;
        assert_eq!(q.is_object(), expect);
        let examples = b.tool(json!({"call":"examples","ref":other}));
        assert_eq!(examples["data"], json!([]));
        let denied = b.tool(json!({"call":"improve","ref":other,"args":checks}));
        assert_eq!(denied["fault"], "example");
        let retained = b.tool(json!({"call":"check","ref":other,"args":history}));
        assert_eq!(retained["data"][0]["ok"], true);
        let graph = a.tool(json!({"call":"graph","ref":id}));
        let restored = b.tool(json!({"call":"graph","ref":other}));
        assert_eq!(graph["data"], restored["data"]);
        assert_eq!(
            number(&graph["n"]) as usize,
            graph["data"].as_array().unwrap().len()
        );
        let i = e.record(&img, &input, &actual);
        e.connect(i, start, after);
        if step < rounds {
            assert_eq!(q["call"], "improve");
            let at = number(&after["at"]) as usize;
            history.as_array_mut().unwrap().push(checks[at].clone());
        }
    }
}

fn reject(a: &mut Agent, e: &mut Evidence, data: &[u8]) {
    let error = a.import(&append_digest(data), 2);
    assert_eq!(error[0], -1, "{data:?}");
    e.invalid(data);
}

fn op_value(op: u8, x: u64, y: u64) -> Option<u64> {
    let ge = x >= y;
    let eq = x == y;
    match op {
        32 => x.checked_add(y),
        33 => x.checked_sub(y),
        34 => x.checked_mul(y),
        35 => Some(ge.into()),
        36 => Some(x.min(y)),
        37 => Some(x.max(y)),
        38 => x.checked_div(y),
        39 => x.checked_rem(y),
        40 => Some(eq.into()),
        41 => Some((ge && eq).into()),
        42 => Some((ge || eq).into()),
        43 => Some(x.saturating_sub(y)),
        44 => Some(x.abs_diff(y)),
        45 => Some(if ge { y } else { 0 }),
        46 => Some((ge != eq).into()),
        _ => unreachable!(),
    }
}

fn reference(op: u8, xs: &[u64]) -> Answer {
    let mut out = vec![];
    for (i, pair) in xs.chunks_exact(2).enumerate() {
        let value = op_value(op, pair[0], pair[1]).ok_or((7, i as u64))?;
        out.extend(value.to_le_bytes());
    }
    Ok(out)
}

fn operators(a: &mut Agent, b: &mut Agent, e: &mut Evidence) {
    let names = [
        "add",
        "sub",
        "mul",
        "ge",
        "min",
        "max",
        "div",
        "rem",
        "eq",
        "and",
        "or",
        "shortfall",
        "distance",
        "mask",
        "xor",
    ];
    for (op, name) in (32u8..=46).zip(names) {
        let args = match op {
            41 | 42 | 46 => json!([
                ["arg", 0],
                ["arg", 1],
                ["ge", 0, 1],
                ["eq", 0, 1],
                [name, 2, 3]
            ]),
            45 => json!([["arg", 0], ["arg", 1], ["ge", 0, 1], [name, 2, 1]]),
            _ => json!([["arg", 0], ["arg", 1], [name, 0, 1]]),
        };
        let card = a.tool(json!({"call":"compile","args":args,"take":0}));
        let id = u32::try_from(number(&card["ref"])).unwrap();
        let img = a.export(id, 4);
        assert_eq!(img[img.len() - 35], op);
        let loaded = b.load(&img, 1);
        let xs = [5, 2, 3, 3, 0, 1];
        let input = words(&xs);
        let got = b.run(loaded, &input, 4, 1);
        assert_eq!(got, reference(op, &xs));
        e.record(&img, &input, &got);
        for n in [63usize, 64, 65, 129] {
            let mut pairs = (0..n as u64)
                .flat_map(|i| [i + 2, i + 1])
                .collect::<Vec<_>>();
            if n >= 64 {
                let bad = if n == 64 { 63 } else { 64 };
                let pair = match op {
                    32 | 34 => [u64::MAX, 2],
                    33 => [0, 1],
                    _ => [u64::MAX, 0],
                };
                pairs[bad * 2..bad * 2 + 2].copy_from_slice(&pair);
            }
            assert_eq!(b.run(loaded, &words(&pairs), 2, 2), reference(op, &pairs));
        }
    }
}
