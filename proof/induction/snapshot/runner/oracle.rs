type Label = (u64, u64, u64, u64, u64, Vec<u64>);

fn fetch(agent: &mut Agent, cases: &mut File) -> (Vec<u8>, Value) {
    let catalog = agent.ask(json!([51]));
    let bundle = agent.ask(json!([29, 4]));
    assert_eq!(bundle[0], 20);
    let src: Vec<u8> = from_value(bundle[2][3].clone()).unwrap();
    let desc = &catalog[3][4];
    let digest: Vec<u8> = from_value(desc[6].clone()).unwrap();
    assert_eq!(digest.len(), 32);
    let key = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert_eq!(bundle[1], key);
    let schema: Value =
        serde_json::from_str(include_str!("../../../../ecosystem/protocol.json")).unwrap();
    let mut declared = schema["rx"].clone();
    assert_eq!(declared[3], "jobs");
    declared[3] = catalog[3].clone();
    assert_eq!(catalog, declared);
    assert_eq!(catalog, json!([51, 1, 16777215, catalog[3], catalog[4]]));
    let groups = catalog[4].as_array().unwrap();
    assert!(groups.starts_with(&[json!([67, 3]), json!([68, 3, 4]), json!([69, 38])]));
    let tape = schema["exchange"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item[0] == json!([51, 69]))
        .unwrap();
    assert_eq!(agent.ask(tape[0].clone()), tape[1]);
    assert_eq!(desc, &json!([4, 4, 5, 0, 4, 1, digest]));
    let plan = agent.ask(json!([12, src]));
    let code: Vec<[u64; 3]> = from_value(plan[1][2].clone()).unwrap();
    let roots: Vec<[u64; 3]> = from_value(plan[1][3].clone()).unwrap();
    let dag = &plan[1][5];
    assert_eq!(plan, json!([12, [4, ["balance p"], code, roots, [], dag]]));
    assert_eq!(agent.ask(json!([4, src])), json!([4, dag]));
    assert_eq!(dag, &json!([1, 1, dag[2], dag[3]]));
    assert_eq!(dag[2][0], json!([0, 0, 8, 1, "balance p", []]));
    let nodes: Vec<Label> = from_value(json!(&dag[2].as_array().unwrap()[1..])).unwrap();
    let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
    writeln!(
        cases,
        "import SnapshotCheck\nimport TapeColumns\nnamespace Snapshot"
    )
    .unwrap();
    writeln!(
        cases,
        "def live : Sample := ⟨{src:?},{code:?},{roots:?},{nodes:?},{sinks:?}⟩"
    )
    .unwrap();
    writeln!(
        cases,
        "theorem certificate : certify live = true := by decide +kernel"
    )
    .unwrap();
    writeln!(
        cases,
        "theorem semantics : Meaning live := sound certificate"
    )
    .unwrap();
    (src, dag.clone())
}

type Input = [u64; 4];
type Output = [u64; 5];

fn oracle([cost, stake, earned, has]: Input) -> Result<Output, i64> {
    let gross = u64::try_from(u128::from(cost) + u128::from(stake)).map_err(|_| 3)?;
    if earned > has {
        return Err(7);
    }
    let ok = has >= cost;
    let free = (has - earned).min(cost);
    Ok([
        has,
        gross.saturating_sub(has),
        u64::from(ok),
        if ok { free } else { 0 },
        if ok { cost - free } else { 0 },
    ])
}

fn encode(row: &[u64]) -> Vec<u8> {
    row.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn single(agent: &mut Agent, src: &[u8], dag: &Value, input: Input) -> String {
    let [cost, stake, earned, has] = input;
    let trace = agent.ask(json!([34,src,[cost,stake,earned],[{"who":"p","has":has}]]));
    let row = agent.packed(4, &encode(&input));
    let observed = match oracle(input) {
        Ok(ys) => {
            let [_, gap, ok, paid, due] = ys;
            let free = has - earned;
            let cut = free.min(cost);
            let regs = [
                has,
                cost,
                stake,
                cost + stake,
                gap,
                ok,
                earned,
                free,
                cut,
                paid,
                cost - cut,
                due,
            ];
            let result = json!([1, [[0, has], [0, gap], [5, ok == 1], [0, paid], [0, due]]]);
            assert_eq!(trace, json!([34, dag, regs, result]));
            let bytes = row.unwrap();
            assert_eq!(bytes, encode(&ys));
            let words = bytes
                .chunks_exact(8)
                .map(|word| u64::from_le_bytes(word.try_into().unwrap()))
                .collect::<Vec<_>>();
            format!("some {words:?}")
        }
        Err(node) => {
            let mut regs = vec![has, cost, stake];
            if node == 7 {
                regs.extend([
                    cost + stake,
                    (cost + stake).saturating_sub(has),
                    u64::from(has >= cost),
                    earned,
                ]);
            }
            assert_eq!(trace, json!([34, dag, regs, [-1, 7, node]]));
            assert_eq!(row, Err([-1, 7, 0]));
            "none".into()
        }
    };
    format!("⟨{cost},{stake},{earned},{has},{observed}⟩")
}

fn observations(agent: &mut Agent, cases: &mut File, src: &[u8], dag: &Value) -> usize {
    let m = u64::MAX;
    let samples = [
        [0, 0, 0, 0],
        [0, 1, 0, 0],
        [9, 4, 3, 10],
        [9, 4, 5, 9],
        [9, 4, 1, 8],
        [9, 0, 10, 10],
        [17, 3, 0, 21],
        [21, 2, 3, 21],
        [20, 20, 40, 40],
        [1, 1, 2, 1],
        [1, 0, 1, 0],
        [m, 0, 0, m],
        [m, 0, m, m],
        [m, 0, 0, 0],
        [m - 1, 1, m - 1, m],
        [m, 1, 0, m],
        [m, m, m, 0],
        [0, m, m, m],
        [m / 2, m / 2 + 1, 0, 1],
        [m / 2 + 1, m / 2 + 1, m - 1, m - 2],
        [0, 0, m, m - 1],
    ];
    let rows = samples
        .iter()
        .map(|&x| single(agent, src, dag, x))
        .collect::<Vec<_>>();
    writeln!(
        cases,
        "def trials : List Observation := [{}]",
        rows.join(",")
    )
    .unwrap();
    writeln!(
        cases,
        "theorem captured : trials.all matchesRow = true := by decide +kernel"
    )
    .unwrap();
    writeln!(
        cases,
        "theorem answers : ∀ x ∈ trials, Responds live x := observed semantics captured"
    )
    .unwrap();
    for host in [
        json!({"who":"q","has":10}),
        json!({"who":"p","error":1}),
        json!({"who":"p","has":-1}),
    ] {
        assert_eq!(
            agent.ask(json!([34, src, [9, 4, 3], [host]])),
            json!([34, dag, [], [-1, 10, 0]])
        );
    }
    samples.len()
}

fn reject(cases: &mut File) -> usize {
    let corrupt = [
        ("owner", "src := live.src.set 2 113"),
        ("read", "code := live.code.set 0 [10,3,0]"),
        ("slot", "code := live.code.set 6 [10,3,0]"),
        ("type", "roots := live.roots.set 2 [0,5,0]"),
        ("effect", "nodes := live.nodes.set 0 (2,16,1,0,0,[0])"),
        ("edge", "nodes := live.nodes.set 3 (2,32,1,0,0,[2,2])"),
        ("sink", "sinks := live.sinks.set 0 14"),
    ];
    for (name, change) in corrupt {
        writeln!(
            cases,
            "theorem reject_{name} : certify {{ live with {change} }} = false := by decide +kernel"
        )
        .unwrap();
    }
    corrupt.len()
}

fn audit(cases: &mut File) -> usize {
    let scope: Value = serde_json::from_str(include_str!("../scope.json")).unwrap();
    let live = read_to_string(env::var_os("SNAPSHOT_CASES").unwrap()).unwrap();
    let modules = [
        ("Slot", include_str!("../Slot.lean")),
        ("Quote", include_str!("../Quote.lean")),
        ("Spend", include_str!("../Spend.lean")),
        ("Bridge", include_str!("../Bridge.lean")),
        ("SnapshotCheck", include_str!("../SnapshotCheck.lean")),
        ("Live", live.as_str()),
    ];
    let mut names = BTreeSet::new();
    assert_eq!(scope["kernel"].as_object().unwrap().len(), modules.len());
    for (name, content) in modules {
        let items = content
            .lines()
            .filter_map(|line| line.strip_prefix("theorem "))
            .map(|line| line.split_ascii_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(scope["kernel"][name], json!(items));
        for item in items {
            assert!(item.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            assert!(names.insert(format!("``Snapshot.{item}")));
        }
    }
    let list = names.into_iter().collect::<Vec<_>>();
    writeln!(
        cases,
        "run_cmd inspectProofs [{}]\nend Snapshot",
        list.join(",")
    )
    .unwrap();
    list.len()
}
