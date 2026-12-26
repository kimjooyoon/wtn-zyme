#[derive(Default)]
struct Results {
    proof: Vec<Value>,
    classes: [usize; 7],
    bytes: usize,
    n: usize,
}

fn names(keys: &[Value]) -> Calls {
    schedule(keys.iter().map(|k| k.as_str().unwrap().to_owned()))
}

impl Lab {
    fn compare(
        &self,
        seen: &mut Results,
        tag: usize,
        seed: &Seed,
        actor: usize,
        calls: &Calls,
    ) -> Vec<u8> {
        let actual = Root::new(seed);
        let bin = encode(seed, calls);
        let out = actual.query(&self.program, &["3", &actor.to_string()], &bin);
        assert_eq!(&actual.read(), seed);
        assert_eq!(fs::read_dir(&actual.0).unwrap().count(), 2);
        let rows = lines(&out);
        assert_eq!(rows.len(), calls.len());
        if let Some((peer, _)) = &self.linked {
            let reference = Root::new(seed);
            let raw = rpc(calls
                .iter()
                .map(|(n, key)| (*n, "reward_status", json!({"id":key}))));
            let answer = reference.query(peer, &[".", "mcp", "--as", self.actor(actor)], &raw);
            assert_eq!(&reference.read(), seed);
            assert_eq!(body(&answer), out.as_slice(), "{tag} {actor}");
        }
        let mut receipts = BTreeMap::new();
        for ((id, key), row) in calls.iter().zip(&rows) {
            assert_eq!(row["id"], *id);
            assert_eq!(row["jsonrpc"], "2.0");
            let reply = &row["result"];
            let class = if reply["isError"] == true {
                assert!(reply.get("structuredContent").is_none());
                let msg = reply["content"][0]["text"].as_str().unwrap();
                self.spec["errors"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|v| v == &json!(msg.as_bytes()))
                    .unwrap()
            } else {
                let data = &reply["structuredContent"];
                assert_eq!(data["author"], self.actor(actor));
                assert_eq!(data["id"], key.as_str());
                assert_eq!(data["scope"], "text");
                let code = self.spec["status"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|v| v == &data["status"])
                    .unwrap();
                assert!(code >= 2);
                if code == 6 {
                    let gross = data["gross"].as_u64().unwrap();
                    let fee = gross.div_ceil(20);
                    assert_eq!(data["sponsor"], self.actor(1));
                    assert_eq!(data["fee"], fee);
                    assert_eq!(data["net"], gross - fee);
                    let name = (
                        data["sponsor"].as_str().unwrap(),
                        data["receipt"].as_str().unwrap(),
                    );
                    if let Some(previous) = receipts.insert(name, gross - fee) {
                        assert_eq!(previous, gross - fee);
                    }
                } else {
                    for k in ["sponsor", "fee", "gross", "net"] {
                        assert!(data.get(k).is_none());
                    }
                }
                code
            };
            seen.classes[class] += 1;
        }
        assert!(receipts.len() <= 1);
        seen.n += rows.len();
        seen.bytes += out.len();
        seen.proof.push(json!([
            tag,
            actor,
            calls.len(),
            deals::hash(&bin),
            deals::hash(&out),
            receipts.len(),
            receipts.values().sum::<u64>()
        ]));
        out
    }
}

impl Lab {
    fn rejects(&self, seed: &Seed) -> usize {
        let d = Root::new(seed);
        let queries = schedule(["ocr1".to_owned(), "ocr2".to_owned()]);
        let good = encode(seed, &queries);
        let mut checked = 0;
        let mut reject = |args: &[&str], input: &[u8], code: u8, at: usize| {
            let (p, _) = d.run(&self.program, args, input, false);
            assert_eq!(p.status.code(), Some(1));
            assert!(p.stdout.is_empty());
            assert_eq!(
                p.stderr,
                format!("[-1,{code},{at}]\n").as_bytes(),
                "{checked}"
            );
            assert_eq!(&d.read(), seed);
            checked += 1;
        };
        let ok = ["3", "2"];
        for args in [
            vec![],
            vec!["3"],
            vec!["0", "2"],
            vec!["3", "0"],
            vec!["3", "5"],
            vec!["3", "2", "4"],
        ] {
            reject(&args, &good, 18, 0);
        }
        for i in [0, 4, 5, 6, 7, 8, 11] {
            let mut bad = good.clone();
            bad[i] ^= 1;
            reject(&ok, &bad, 27, 0);
        }
        for (index, at) in [(12, 2), (44, 0), (76, 1)] {
            let mut bad = good.clone();
            bad[index] ^= 1;
            reject(&ok, &bad, 31, at);
        }
        for end in [
            0,
            1,
            11,
            12,
            44,
            76,
            108,
            109,
            110,
            111,
            119,
            good.len() - 1,
        ] {
            let cut = if end < 12 {
                good[..end].to_vec()
            } else {
                wrap(&good[12..end])
            };
            reject(&ok, &cut, 27, 0);
        }
        reject(&ok, &[good.clone(), good.clone()].concat(), 27, 0);
        reject(&ok, &vec![0; 65537], 4, 0);
        reject(&ok, &wrap(&[&good[12..], &[0]].concat()), 27, 2);
        for n in [0, 129] {
            let repeated = vec![(1, "ocr1".into()); n];
            reject(&ok, &encode(seed, &repeated), 4, 0);
        }
        for key in [
            "".into(),
            "x".repeat(501),
            "a b".into(),
            "x#".into(),
            "x\nclaim".into(),
        ] {
            let mut bad = queries.clone();
            bad[1].1 = key;
            reject(&ok, &encode(seed, &bad), 26, 1);
        }
        for id in [0, 1 << 53, u64::MAX, queries[0].0] {
            let mut bad = queries.clone();
            bad[1].0 = id;
            reject(&ok, &encode(seed, &bad), 26, 1);
        }
        let mut invalid = good.clone();
        *invalid.last_mut().unwrap() = 255;
        reject(&ok, &invalid, 26, 1);
        let path = d.0.join(NAMES[0]);
        let extra = d.0.join("other");
        fs::hard_link(&path, &extra).unwrap();
        reject(&ok, &good, 18, 0);
        fs::remove_file(extra).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        reject(&ok, &good, 18, 0);
        checked
    }

    fn measure(&self, seed: &Seed, calls: &Calls, answer: &[u8]) -> Value {
        let Some((peer, _)) = &self.linked else {
            return Value::Null;
        };
        let requests = rpc(calls
            .iter()
            .map(|(id, name)| (*id, "reward_status", json!({"id":name}))));
        let binary = encode(seed, calls);
        self.measure_pair(peer, seed, calls.len(), &requests, &binary, answer)
    }

    fn measure_pair(
        &self,
        peer: &Path,
        seed: &Seed,
        count: usize,
        requests: &[u8],
        binary: &[u8],
        answer: &[u8],
    ) -> Value {
        let mut metrics = json!({
            "bytes":[requests.len(),binary.len(),answer.len()],
            "operations":score(count as u64,1,100),
            "batches":score(1,1,100)
        });
        for (key, peak) in [("runs", false), ("rss", true)] {
            let n = self.cases["clock"][key].as_u64().unwrap() as usize;
            let mut samples = [vec![], vec![]];
            for i in 0..n {
                for side in [i % 2, 1 - i % 2] {
                    let d = Root::new(seed);
                    let (out, metric) = if side == 0 {
                        d.run(peer, &[".", "mcp", "--as", self.actor(2)], requests, peak)
                    } else {
                        d.run(&self.program, &["3", "2"], binary, peak)
                    };
                    assert!(out.status.success() && out.stderr.is_empty());
                    let actual = if side == 0 {
                        body(&out.stdout)
                    } else {
                        out.stdout.as_slice()
                    };
                    assert_eq!(actual, answer);
                    assert_eq!(&d.read(), seed);
                    samples[side].push(metric);
                }
            }
            let [initial, projected] = samples.each_ref().map(|xs| {
                let mut ordered = xs.clone();
                ordered.sort_unstable();
                assert_eq!(n % 2, 1);
                ordered[n / 2]
            });
            let kind = if peak { "rss" } else { "ns" };
            metrics[kind] = score(initial, projected, 1000);
            metrics[format!("{kind}_samples")] = json!(samples);
        }
        metrics
    }
}
