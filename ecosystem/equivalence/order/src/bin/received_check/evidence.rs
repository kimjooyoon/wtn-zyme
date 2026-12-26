struct Lab {
    host: Value,
    spec: Value,
    cases: Value,
    wtn: PathBuf,
    program: PathBuf,
    linked: Option<(PathBuf, String)>,
}

fn data(name: &str) -> PathBuf {
    fs::canonicalize(env::var_os(name).unwrap()).unwrap()
}

fn fingerprint(path: &Path) -> String {
    deals::hash(&fs::read(path).unwrap())
}

impl Lab {
    fn open() -> Self {
        let cases: Value = serde_json::from_slice(CASES).unwrap();
        let linked = match (
            env::var_os("WTN_CANDIDATE"),
            env::var("WTN_CANDIDATE_SHA256"),
        ) {
            (None, Err(env::VarError::NotPresent)) => None,
            (Some(p), Ok(check)) => {
                let path = PathBuf::from(p);
                assert!(path.is_absolute() && path.is_file());
                assert_eq!(fingerprint(&path), check);
                Some((path, check))
            }
            _ => panic!(),
        };
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        assert_eq!(spec["host"][1], deals::hash(HOST));
        Self {
            cases,
            spec,
            host: serde_json::from_slice(HOST).unwrap(),
            linked,
            program: env::current_exe().unwrap().with_file_name("received"),
            wtn: data("WTN"),
        }
    }

    fn actor(&self, index: usize) -> &str {
        self.host["actors"][index].as_str().unwrap()
    }

    fn stamp(&self) -> [String; 3] {
        [
            fingerprint(&self.wtn),
            fingerprint(&self.program),
            self.linked
                .as_ref()
                .map(|(p, _)| fingerprint(p))
                .unwrap_or_default(),
        ]
    }

    fn publish(&self, dir: &Root, actor: usize, id: &str, text: &str) {
        let who = self.actor(actor);
        let value = checked(dir.mcp(
            &self.wtn,
            "--as",
            who,
            "complain",
            json!({"id":id,"text":text}),
        ));
        assert_eq!(value, json!({"author":who,"id":id,"status":"published"}));
    }

    fn setup(&self, amount: u64) -> Seed {
        let dir = Root::new(&[vec![], vec![]]);
        dir.add(&self.wtn, &format!("deposit {} {amount}", self.actor(1)));
        for row in self.host["questions"].as_array().unwrap() {
            assert_eq!(row[3], 1);
            self.publish(
                &dir,
                row[1].as_u64().unwrap() as usize,
                row[0].as_str().unwrap(),
                row[2].as_str().unwrap(),
            );
        }
        let seed = dir.read();
        let old = dir.mcp(
            &self.wtn,
            "--as",
            self.actor(2),
            "reward_status",
            json!({"id":self.host["questions"][0][0]}),
        );
        assert_eq!(old["error"]["code"], -32602);
        assert_eq!(dir.read(), seed);
        seed
    }

    fn pay(&self, source: &Seed, idx: usize, gross: u64) -> (Seed, String) {
        let dir = Root::new(source);
        let who = self.actor(1);
        let row = &self.host["questions"][idx];
        let receiver = self.actor(row[1].as_u64().unwrap() as usize);
        let mut args = json!({"id":row[0],"reward":gross});
        let review = checked(dir.mcp(&self.wtn, "--sponsor", who, "review_reward", args.clone()));
        assert_eq!(&dir.read(), source);
        assert_eq!(review["author"], receiver);
        assert_eq!(review["text"], row[2]);
        assert_eq!(review["sponsor"], who);
        assert_eq!(review["gross"], gross);
        assert_eq!(review["fee"], gross.div_ceil(20));
        assert_eq!(review["net"], gross - gross.div_ceil(20));
        args["review_id"] = review["review_id"].clone();
        let mut stale = args.clone();
        stale["id"] = self.host["questions"][usize::from(idx == 0)][0].clone();
        let wrong = dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", stale);
        assert_eq!(wrong["result"]["isError"], true);
        assert_eq!(&dir.read(), source);
        let paid = checked(dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", args.clone()));
        assert_eq!(paid["status"], "paid");
        for field in [
            "id", "author", "sponsor", "gross", "fee", "net", "receipt", "spend",
        ] {
            assert_eq!(paid[field], review[field]);
        }
        let mut expected = source.clone();
        let key = paid["receipt"].as_str().unwrap().to_owned();
        expected[1].extend(format!("pay {who} {receiver} {gross} {key}\n").as_bytes());
        assert_eq!(dir.read(), expected);
        let repeated = dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", args);
        assert_eq!(repeated["result"]["isError"], true);
        assert_eq!(dir.read(), expected);
        (expected, key)
    }

    fn first(&self, source: &Seed) -> (Seed, Seed) {
        let dir = Root::new(source);
        let row = &self.host["order"];
        let key = &row[0];
        let buyer = self.actor(row[1].as_u64().unwrap() as usize);
        let seller = self.actor(row[2].as_u64().unwrap() as usize);
        checked(dir.mcp(
            &self.wtn,
            "--as",
            buyer,
            "want",
            json!({"id":key,"reward":row[3],"rules":row[4]}),
        ));
        let before = dir.read();
        let rejected = dir.mcp(
            &self.wtn,
            "--as",
            seller,
            "give",
            json!({"id":key,"text":row[5]}),
        );
        assert_eq!(rejected["result"]["isError"], true);
        assert_eq!(before, dir.read());
        checked(dir.mcp(
            &self.wtn,
            "--as",
            seller,
            "give",
            json!({"id":key,"text":row[6]}),
        ));
        let text = checked(dir.mcp(&self.wtn, "--as", buyer, "read", json!({"id":key})));
        assert_eq!(text["value"], row[6]);
        let audit = checked(dir.mcp(&self.wtn, "--as", buyer, "audit", json!({})));
        assert_eq!(audit["adds_up"], true);
        assert_eq!(audit["places"]["fees"], self.host["expected"]["fees"][1]);
        let balances = checked(dir.mcp(
            &self.wtn,
            "--as",
            buyer,
            "balances",
            json!({"people":&self.host["actors"].as_array().unwrap()[1..]}),
        ));
        for (i, expected) in self.host["expected"]["done"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            assert_eq!(&balances["accounts"][self.actor(i + 1)]["earned"], expected);
        }
        let done = dir.read();
        assert!(done[0] == source[0] && done[1].starts_with(&before[1]));
        (before, done)
    }
}
