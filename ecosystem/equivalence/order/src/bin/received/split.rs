use super::*;
use std::os::unix::fs::MetadataExt;

const SCENARIO: &[u8] = include_bytes!("../../../received.split.json");

#[derive(Deserialize)]
struct Scenario {
    id: u16,
    env: String,
    deposit: u64,
    actor: [usize; 2],
    question: (String, String, bool),
    reward: [u64; 3],
    stages: [String; 4],
    visibility: [[usize; 2]; 4],
    identity: bool,
    expected: Value,
}

pub(super) fn check(run: &Run<'_>) -> Value {
    let case: Scenario = serde_json::from_slice(SCENARIO).unwrap();
    let Some(pin) = env::var_os(&case.env) else {
        return Value::Null;
    };
    assert_eq!(pin.to_str(), Some(run.cases.source.as_str()));
    let (peer, _) = run.lab.linked.as_ref().unwrap();
    let [sponsor, author] = case.actor.map(|i| run.lab.actor(i));
    let (key, text, consent) = &case.question;
    let [gross, fee, net] = case.reward;
    let author_view = |dir: &Root, method: &str, args: Value| {
        checked(dir.mcp(peer, "--as", author, method, args))
    };
    let sponsor_view = |dir: &Root, method: &str, args: Value| {
        checked(dir.mcp(peer, "--sponsor", sponsor, method, args))
    };
    let origin = Root::new(&[vec![], vec![]]);
    origin.add(peer, &format!("deposit {sponsor} {}", case.deposit));
    let before = origin.read();
    let head = author_view(&origin, "ledger_head", json!({}));
    assert!(*consent);
    let q = author_view(
        &origin,
        "complain",
        json!({"id":key,"text":text,"public":consent}),
    );
    assert_eq!(q, json!({"status":"published","author":author,"id":key}));
    let after = author_view(&origin, "ledger_head", json!({}));
    assert_eq!(head, after);
    let published = origin.read();
    assert_ne!(before[0], published[0]);
    assert_eq!(before[1], published[1]);
    let reviewer = Root::new(&published);
    for name in NAMES {
        let inode = |dir: &Root| {
            let meta = fs::metadata(dir.0.join(name)).unwrap();
            (meta.dev(), meta.ino())
        };
        assert_ne!(inode(&origin), inode(&reviewer));
    }
    let queue = |dir: &Root| {
        sponsor_view(dir, "reward_queue", json!({}))["items"]
            .as_array()
            .unwrap()
            .clone()
    };
    let pending = queue(&reviewer);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["id"], key.as_str());
    let review = sponsor_view(&reviewer, "review_reward", json!({"id":key,"reward":gross}));
    assert_eq!(review["author"], author);
    assert_eq!(review["text"], text.as_str());
    assert_eq!(review["net"], net);
    assert_eq!(review["fee"], fee);
    assert_eq!(reviewer.read(), published);
    let paid = sponsor_view(
        &reviewer,
        "reward_demand",
        json!({"id":key,"reward":gross,"review_id":review["review_id"]}),
    );
    assert_eq!(paid["status"], "paid");
    assert_eq!(paid["receipt"], review["receipt"]);
    let receipt = paid["receipt"].as_str().unwrap();
    let mut funded = published.clone();
    funded[1].extend(format!("pay {sponsor} {author} {gross} {receipt}\n").as_bytes());
    assert_eq!(reviewer.read(), funded);
    assert_eq!(origin.read(), published);
    assert!(queue(&reviewer).is_empty());
    assert_eq!(queue(&origin), pending);
    let order = &run.lab.host["order"];
    let id = order[0].as_str().unwrap();
    let maker = run.lab.actor(order[2].as_u64().unwrap() as usize);
    let args = json!({"id":id,"reward":order[3],"rules":order[4]});
    let denied = origin.mcp(peer, "--as", author, "want", args.clone());
    assert_eq!(denied["result"]["isError"], true);
    assert_eq!(origin.read(), published);
    author_view(&reviewer, "want", args);
    let offered = reviewer.read();
    assert!(offered[1].starts_with(&funded[1]) && offered[1] != funded[1]);
    let give =
        |text: &Value| reviewer.mcp(peer, "--as", maker, "give", json!({"id":id,"text":text}));
    assert_eq!(give(&order[5])["result"]["isError"], true);
    assert_eq!(reviewer.read(), offered);
    checked(give(&order[6]));
    let delivered = reviewer.read();
    assert!(delivered[1].starts_with(&offered[1]) && delivered[1] != offered[1]);
    assert_eq!(delivered[0], funded[0]);
    assert_eq!(give(&order[6])["result"]["isError"], true);
    assert_eq!(reviewer.read(), delivered);
    let list = [(0, key.as_str()), (2, receipt), (2, id), (1, id)];
    let input = run.spec.request(&list, true);
    let seeds = [&before, &published, &funded, &delivered];
    let mut proof = Vec::new();
    let mut faults = [0usize; 2];
    let mut balances = [0u64; 4];
    let actor_idx = case.actor[1].to_string();
    for (at, seed) in seeds.into_iter().enumerate() {
        let reference = Root::new(seed);
        let raw = reference.query(peer, &[".", "mcp", "--as", author], &input);
        let replies = body(&raw);
        let rows = lines(replies);
        assert_eq!(rows.len(), list.len());
        let status = &rows[0]["result"];
        if at == 0 {
            assert_eq!(status["isError"], true);
        } else {
            let data = &status["structuredContent"];
            assert_eq!(data["status"], case.stages[at]);
            assert_eq!(data["receipt"], receipt);
            assert_eq!(data["net"].as_u64(), (at >= 2).then_some(net));
        }
        assert_eq!(rows[1]["result"]["isError"] == true, at < 2);
        assert_eq!(rows[2]["result"]["isError"] == true, at < 3);
        assert_eq!(rows[3]["result"]["isError"] == true, at < 3);
        let view = author_view(&reference, "balances", json!({"people":[author,maker]}));
        if at == 3 {
            assert_eq!(rows[3]["result"]["structuredContent"]["value"], order[6]);
            assert_eq!(
                rows[2]["result"]["structuredContent"]["paid"]["gross"],
                order[3]
            );
            assert_eq!(
                view["accounts"][maker]["earned"],
                run.lab.host["expected"]["done"][2]
            );
        }
        balances[at] = view["accounts"][author]["earned"].as_u64().unwrap();
        assert_eq!(&reference.read(), seed);
        let wire = frame(seed, &list);
        for (index, target) in seeds.into_iter().enumerate() {
            let dir = Root::new(target);
            let (out, _) = dir.run(&run.lab.program, &["3", &actor_idx], &wire, false);
            if at == index {
                assert!(out.status.success() && out.stderr.is_empty());
                assert_eq!(out.stdout, replies);
            } else {
                let bad = usize::from(seed[0] == target[0]);
                assert_ne!(seed[bad], target[bad]);
                assert_eq!(out.status.code(), Some(1));
                assert!(out.stdout.is_empty());
                assert_eq!(out.stderr, format!("[-1,31,{bad}]\n").as_bytes());
                faults[bad] += 1;
            }
            assert_eq!(&dir.read(), target);
        }
        proof.push(json!([deals::hash(&wire), deals::hash(replies)]));
    }
    let observed = case.visibility.map(|pair| pair.map(|i| balances[i]));
    assert_eq!(balances, [0, 0, net, net - order[3].as_u64().unwrap()]);
    assert_eq!(origin.read(), published);
    assert_eq!(reviewer.read(), delivered);
    let records = json!({"issue":case.id,"rows":seeds.len()*list.len(),"faults":faults,"earned":observed,
        "sha256":deals::hash(&serde_json::to_vec(&proof).unwrap())});
    assert_eq!(records, case.expected);
    json!({"checks":records,"identity":case.identity,"sha256":deals::hash(SCENARIO)})
}
