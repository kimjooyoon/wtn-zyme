impl Session {
    fn new(cfg: &Value) -> Self {
        let spec: Value =
            serde_json::from_str(&fs::read_to_string("context.json").unwrap()).unwrap();
        let contract = &cfg["contract"];
        for (key, lane) in [("records", "records"), ("find", "lookups")] {
            assert_eq!(spec[key]["cache"], format!("fifo:{}", contract[lane]));
        }
        assert_eq!(spec["find"]["wire"][0], 56);
        assert_eq!(spec["budget"]["execution_floor"], contract["floor"]);
        assert_eq!(contract["records"], 8);
        assert_eq!(contract["lookups"], 2);
        let batch: Vec<u64> = from_value(cfg["batch"].clone()).unwrap();
        Self {
            agent: Agent::open(None).unwrap(),
            log: vec![],
            steps: vec![],
            input: words(batch.iter().copied()),
            batch,
            probes: 0,
            stale: 0,
            batches: 0,
            wire: 0,
            budget: 4096,
        }
    }

    fn send(&mut self, frame: Value, limit: u64) -> Value {
        let mut reply = self.agent.request(&frame).unwrap();
        assert_eq!(reply[0], frame[0]);
        self.wire += 1;
        let mut page = reply[1].take();
        if page.is_null() {
            assert!(limit < 112);
            return page;
        }
        let left = page["left"].as_u64().unwrap();
        page["left"] = json!(self.budget);
        let cost = serde_json::to_vec(&page.to_string()).unwrap().len() as u64 + 5;
        assert_eq!(left + cost, self.budget);
        assert!(cost <= limit.min(4096) && left >= 17);
        self.budget = left;
        page.as_object_mut().unwrap().remove("left");
        page
    }

    fn call(&mut self, mut q: Value) -> Value {
        let limit = q["tokens"].as_u64().unwrap_or(4096);
        self.budget = 65536;
        q["tokens"] = json!(limit);
        q["remaining"] = json!(self.budget);
        q["reserve"] = json!(17);
        self.send(json!([52, q]), limit)
    }

    fn get(&mut self, key: usize) -> Value {
        self.call(json!({"get":key,"take":64}))
    }

    fn resident(&self, key: usize) -> bool {
        let lookup = self.log[key - 1].kind == Lookup;
        let newer = self.log[key..]
            .iter()
            .filter(|x| (x.kind == Lookup) == lookup)
            .count();
        newer < if lookup { 2 } else { 8 }
    }

    fn probe(&mut self, kind: Kind, guard: Option<[bool; 2]>) {
        let mut live = vec![];
        let mut programs = vec![];
        for key in 1..=self.log.len() + 1 {
            let page = self.get(key);
            let image = self.agent.program_image(key as u32);
            let batch = self.agent.program_batch(key as u32, &self.input);
            self.probes += 1;
            if key > self.log.len() || !self.resident(key) {
                assert_eq!(page["fault"], "reference", "{key} {page}");
                assert_eq!(page["at"], 0);
                assert_eq!(image, Err((36, 0)));
                assert_eq!(batch, Err((36, 0)));
                self.stale += usize::from(key <= self.log.len());
                continue;
            }
            live.push(id(&page));
            if batch.is_ok() {
                programs.push(key)
            }
            let row = &self.log[key - 1];
            assert_eq!(page["ref"], key);
            assert_eq!(page["data"], row.rows);
            assert_eq!(page["n"], row.rows.as_array().unwrap().len());
            assert!(page["next"].is_null());
            if let Some((bytes, expected)) = &row.program {
                assert_eq!(image.as_ref().unwrap(), bytes);
                assert_eq!(batch.as_ref().unwrap(), expected);
                self.batches += 1;
            } else {
                assert_eq!(image, Err((36, 0)));
                assert_eq!(batch, Err((36, 0)));
            }
        }
        if let Some([run, improve]) = guard {
            let any = |k| live.iter().any(|&key| self.log[key - 1].kind == k);
            assert_eq!(run, any(Plain) || any(Learned));
            assert_eq!(improve, any(Learned) || any(Feedback));
        }
        self.steps.push(Step {
            kind,
            serial: self.log.len(),
            live,
            programs,
            guard,
        });
    }

    fn keep(
        &mut self,
        kind: Kind,
        page: Value,
        stage: Option<u8>,
        guard: Option<[bool; 2]>,
    ) -> usize {
        let key = id(&page);
        assert_eq!(key, self.log.len() + 1);
        assert!(page["fault"].is_null());
        let snapshot = self.get(key);
        let rows = &snapshot["data"];
        let data = rows.as_array().unwrap();
        assert_eq!(snapshot["n"], data.len());
        if let Some(first) = page["data"].as_array() {
            assert_eq!(first, &data[..first.len()]);
        }
        let program = stage.map(|i| {
            (
                self.agent.program_image(key as u32).unwrap(),
                predictions(&self.batch, i),
            )
        });
        assert_eq!(program.is_some(), matches!(kind, Plain | Learned));
        self.log.push(Saved {
            kind,
            rows: rows.clone(),
            program,
        });
        self.probe(kind, guard);
        key
    }

    fn add(&mut self, kind: Kind, q: Value, stage: Option<u8>) -> usize {
        let page = self.call(q);
        self.keep(kind, page, stage, None)
    }

    fn guard(&mut self, run: bool, improve: bool) -> usize {
        let available = if run { "available" } else { "needs_program" };
        let trainable = if improve {
            "available"
        } else {
            "needs_examples"
        };
        let reply = self.send(
            json!([56, [8, ["run", available], ["improve", trainable]], 4096]),
            4096,
        );
        assert_eq!(reply["data"], json!([[1, 2]]));
        self.keep(Lookup, reply, None, Some([run, improve]))
    }

    fn fault(&mut self, q: Value, fault: &str, at: usize) {
        let page = self.call(q);
        assert_eq!(page["fault"], fault, "{page}");
        assert_eq!(page["at"], at);
        assert!(page.get("ref").is_none());
        self.probe(Skip, None);
    }

    fn pauses(&mut self) {
        let page = self.call(json!({"q":"?","tokens":111}));
        assert_eq!(page, json!({"need":112}));
        self.probe(Skip, None);
        assert!(self.send(json!([56, [], 0]), 0).is_null());
        self.probe(Skip, None);
        assert_eq!(self.agent.request(&json!([56, [], true])), Err((27, 2)));
        self.probe(Skip, None);
    }
}
