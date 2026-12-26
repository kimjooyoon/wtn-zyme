use serde_json::{Value, from_value, json};
use std::{
    collections::BTreeSet,
    env,
    fs::{File, read_to_string},
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

struct Agent {
    child: Child,
    frames: usize,
}

impl Agent {
    fn new() -> Self {
        let child = Command::new(env::var_os("ZYME").unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self { child, frames: 0 }
    }

    fn exchange(&mut self, request: &[u8]) -> Vec<u8> {
        let writer = self.child.stdin.as_mut().unwrap();
        let n = u32::try_from(request.len()).unwrap();
        assert!(n < 1 << 24);
        writer.write_all(&n.to_le_bytes()).unwrap();
        writer.write_all(request).unwrap();
        writer.flush().unwrap();
        let reader = self.child.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        reader.read_exact(&mut size).unwrap();
        let len = u32::from_le_bytes(size) as usize;
        assert!((1..1 << 24).contains(&len));
        let mut frame = vec![0; len];
        reader.read_exact(&mut frame).unwrap();
        self.frames += 1;
        frame
    }

    fn ask(&mut self, value: Value) -> Value {
        let frame = self.exchange(&rmp_serde::to_vec(&value).unwrap());
        rmp_serde::from_slice(&frame).unwrap()
    }

    fn packed(&mut self, id: u8, raw: &[u8]) -> Result<Vec<u8>, [i64; 3]> {
        let n = u32::try_from(raw.len()).unwrap();
        let mut frame = vec![0x93, 51, id];
        match n {
            0..=255 => frame.extend([0xc4, n as u8]),
            256..=65535 => {
                frame.push(0xc5);
                frame.extend((n as u16).to_be_bytes());
            }
            _ => {
                frame.push(0xc6);
                frame.extend(n.to_be_bytes());
            }
        }
        frame.extend(raw);
        let response = self.exchange(&frame);
        if !response.starts_with(&[0x93, 51, id, 0xc6]) {
            return Err(rmp_serde::from_slice(&response).unwrap());
        }
        let len = u32::from_be_bytes(response[4..8].try_into().unwrap());
        assert_eq!(len as usize + 8, response.len());
        Ok(response[8..].to_vec())
    }

    fn close(mut self) -> usize {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success());
        let mut tail = Vec::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut tail)
            .unwrap();
        assert!(tail.is_empty());
        self.frames
    }
}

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
        serde_json::from_str(include_str!("../../../ecosystem/protocol.json")).unwrap();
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
    let scope: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let live = read_to_string(env::var_os("SNAPSHOT_CASES").unwrap()).unwrap();
    let modules = [
        ("Slot", include_str!("Slot.lean")),
        ("Quote", include_str!("Quote.lean")),
        ("Spend", include_str!("Spend.lean")),
        ("Bridge", include_str!("Bridge.lean")),
        ("SnapshotCheck", include_str!("SnapshotCheck.lean")),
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

fn batches(agent: &mut Agent) -> (usize, usize) {
    let m = u64::MAX;
    let edges = [0, 1, 2, 7, 19, 20, 21, 255, 1 << 32, m / 2, m - 1, m];
    let mut input = Vec::new();
    let mut output = Vec::new();
    for c in edges {
        for s in edges {
            for e in edges {
                for h in edges {
                    let row = [c, s, e, h];
                    if let Ok(ys) = oracle(row) {
                        input.extend(encode(&row));
                        output.extend(encode(&ys));
                    }
                }
            }
        }
    }
    assert!(input.len() > 65535);
    for n in [0, 1, 7, 8, 63, 64, 65, 127, 128, 129, input.len() / 32] {
        assert_eq!(agent.packed(4, &input[..32 * n]).unwrap(), output[..40 * n]);
    }
    let mut faults = 0;
    for pos in [0, 1, 62, 63, 64, 65, 126, 127, 128] {
        let mut args = input[..32 * 192].to_vec();
        for (first, second) in [([m, 1, 0, m], [1, 0, m, 0]), ([1, 0, m, 0], [m, 1, 0, m])] {
            args[pos * 32..(pos + 1) * 32].copy_from_slice(&encode(&first));
            args[(pos + 1) * 32..(pos + 2) * 32].copy_from_slice(&encode(&second));
            assert_eq!(agent.packed(4, &args), Err([-1, 7, pos as i64]));
            faults += 1;
        }
    }
    for n in [1, 31, 33, 2047, 2049] {
        assert_eq!(agent.packed(4, &input[..n]), Err([-1, 25, (n / 32) as i64]));
        faults += 1;
    }
    (input.len() / 32, faults)
}

fn group(earned: u64, has: u64, items: &[(u64, u8)]) -> Vec<u8> {
    let mut record = u32::try_from(items.len()).unwrap().to_le_bytes().to_vec();
    record.extend(encode(&[earned, has]));
    for (amount, proof) in items {
        record.extend(amount.to_le_bytes());
        record.push(*proof);
    }
    record
}

fn groups(agent: &mut Agent) -> (usize, usize) {
    let m = u64::MAX;
    let mut input = Vec::new();
    let mut out = Vec::new();
    let mut rows = Vec::new();
    let mut expected = Vec::new();
    for i in 0..=130 {
        let (earned, has, xs) = match i {
            0 => (0, 0, vec![]),
            1 => (3, 10, vec![(4, 0), (5, 1)]),
            2 => (m, m, vec![(m, 1), (0, 0)]),
            3 => (0, m, vec![(m / 2, 0), (1, 1)]),
            _ => (
                i,
                i * 7,
                (0..i).map(|j| (j % 19, ((i + j) % 2) as u8)).collect(),
            ),
        };
        input.extend(group(earned, has, &xs));
        let cost = xs.iter().map(|x| x.0).sum();
        let stake = xs.iter().filter(|x| x.1 == 0).map(|x| x.0).sum();
        let row = [cost, stake, earned, has];
        let values = encode(&oracle(row).unwrap());
        out.extend(encode(&row[..2]));
        out.extend(&values);
        rows.extend(encode(&row));
        expected.extend(values);
    }
    assert_eq!(agent.packed(68, &[]), Ok(vec![]));
    assert_eq!(agent.packed(68, &input), Ok(out));
    assert_eq!(agent.packed(4, &rows), Ok(expected));
    let mut invalid = vec![
        (group(0, 0, &[(m, 1), (1, 1)]), 7),
        (group(0, 0, &[(m, 0)]), 7),
        (group(2, 1, &[]), 7),
        (group(0, 1, &[(1, 2)]), 27),
        (group(0, 0, &[(m, 1), (1, 1), (1, 2)]), 7),
        (group(0, 0, &[(1, 2), (m, 1), (1, 1)]), 27),
    ];
    let full = group(0, 1, &[(7, 1)]);
    invalid.extend((1..full.len()).map(|i| (full[..i].to_vec(), 9)));
    let count = invalid.len();
    for (bad, err) in invalid {
        let mut data = input.clone();
        data.extend(bad);
        assert_eq!(agent.packed(68, &data), Err([-1, err, 131]));
    }
    (rows.len() / 32, count)
}

fn tape(
    agent: &mut Agent,
    cases: &mut File,
    index: usize,
    events: &[Input],
    rows: &[[u64; 11]],
    quote: Input,
    quoted: &[u8],
) {
    let mut request = 63u16.to_le_bytes().to_vec();
    let mut terms = Vec::new();
    for &[op, who, arg, n] in events {
        request.push(u8::try_from(op).unwrap());
        request.extend(u16::try_from(who).unwrap().to_le_bytes());
        request.extend(u16::try_from(arg).unwrap().to_le_bytes());
        request.extend(u32::try_from(n).unwrap().to_le_bytes());
        terms.push(format!("⟨{op},{who},{arg},{n}⟩"));
    }
    let bytes = agent.packed(69, &request).unwrap();
    let mut expected = Vec::new();
    for row in rows {
        for (value, width) in row.iter().zip([1, 6, 6, 1, 4, 4]) {
            let word = value.to_le_bytes();
            assert!(word[width..].iter().all(|&x| x == 0));
            expected.extend_from_slice(&word[..width]);
        }
    }
    assert_eq!(bytes, expected);
    let [cost, stake, earned, has] = quote;
    let computed: Vec<_> = quoted
        .chunks_exact(8)
        .map(|part| u64::from_le_bytes(part.try_into().unwrap()))
        .collect();
    assert_eq!(computed, oracle(quote).unwrap());
    let pre = rows.len() - 5;
    let claim = pre + 2;
    writeln!(
        cases,
        "def events{index} : List Book.Event := [{}]",
        terms.join(",")
    )
    .unwrap();
    writeln!(cases, "def receipts{index} : List Book.Row := {rows:?}").unwrap();
    writeln!(cases,"def request{index} : Observation :=
      let prior := receipts{index}[{pre}]?.getD []
      let earned := prior[2]?.getD 0
      ⟨{cost},{stake},UInt64.ofNat earned,UInt64.ofNat (prior[1]?.getD 0 + earned),some {computed:?}⟩").unwrap();
    writeln!(
        cases,
        "theorem ledger{index} : TapeProof.parse {request:?} = .inr (63,events{index}) ∧
      (Book.run {{}} events{index}).2 = receipts{index} ∧
      TapeProof.emit 63 receipts{index} = {bytes:?} ∧
      request{index}.earned = {earned} ∧ request{index}.has = {has} ∧
      words (computeQuote {cost} {stake} {earned} {has}) = request{index}.reply ∧
      request{index}.reply.map (List.drop 2) =
        receipts{index}[{claim}]?.map (fun row => (row.drop 3).take 3) := by decide +kernel
theorem fromLedger{index} : Responds live request{index} :=
    observed (xs:=[request{index}]) semantics (by decide +kernel) _ (by simp)"
    )
    .unwrap();
}

fn escrow(agent: &mut Agent, cases: &mut File) -> (usize, usize) {
    let tests = [
        [7, 3, 9, 4],
        [0, 9, 9, 0],
        [9, 0, 9, 9],
        [9, 5, 3, 3],
        [8, 0, 9, 0],
        [0, 0, 2, 1],
        [999999999, 1, 1000000000, 1],
        [1000000000, 1000000000, 1000000000, 1000000000],
    ];
    let mut count = 0;
    for (index, [free, earned, cost, stake]) in tests.into_iter().enumerate() {
        let mut events = Vec::new();
        if free > 0 {
            events.push([3, 65535, 0, free]);
        }
        if earned > 0 {
            events.push([2, 65535, 0, earned]);
        }
        let n = events.len();
        events.extend([
            [0, 65535, 0, 0],
            [5, 65535, 65535, cost],
            [1, 65535, 65535, 0],
            [6, 65535, 65535, 0],
            [0, 65535, 0, 0],
        ]);
        let book = agent.ask(json!([38, events]));
        assert_eq!(book[0], 38);
        let rows: Vec<[u64; 11]> = from_value(book[1].clone()).unwrap();
        assert_eq!(rows.len(), n + 5);
        assert_eq!(rows[n], [1, free, earned, 0, 0, 0, 0, 0, 0, 0, 0]);
        let e = rows[n][2];
        let has = rows[n][1] + e;
        let row = [cost, stake, e, has];
        count += events.len();
        let [_, _, ok, paid, due] = oracle(row).unwrap();
        let quoted = agent.packed(4, &encode(&row)).unwrap();
        assert_eq!(quoted, encode(&oracle(row).unwrap()));
        tape(agent, cases, index, &events, &rows, row, &quoted);
        let mut full = encode(&[cost, stake]);
        full.extend(quoted);
        assert_eq!(
            agent.packed(68, &group(e, has, &[(stake, 0), (cost - stake, 1)])),
            Ok(full)
        );
        let receipt = [1, free - paid, earned - due, ok, paid, due, 0, 0, 0, 0, 0];
        assert_eq!(rows[n + 1], if ok == 1 { receipt } else { [0; 11] });
        assert_eq!(rows[n + 2], receipt);
        assert_eq!(
            rows[n + 3],
            if ok == 1 {
                [1, free, earned, 2, 0, 0, 0, 0, 0, 0, 0]
            } else {
                [0; 11]
            }
        );
        assert_eq!(rows[n + 4], rows[n]);
    }
    (tests.len(), count)
}

fn main() {
    let mut agent = Agent::new();
    let mut cases = File::create(env::var_os("SNAPSHOT_CASES").unwrap()).unwrap();
    let (src, dag) = fetch(&mut agent, &mut cases);
    let samples = observations(&mut agent, &mut cases, &src, &dag);
    let mutations = reject(&mut cases);
    let (rows, row_faults) = batches(&mut agent);
    let (groups, group_faults) = groups(&mut agent);
    let (ledgers, packed_rows) = escrow(&mut agent, &mut cases);
    let proofs = audit(&mut cases);
    println!(
        "{}",
        json!({"v":1,"scope":"snapshot","proofs":proofs,"observations":samples,"mutations":mutations,
        "rows":rows,"row_faults":row_faults,"groups":groups,"group_faults":group_faults,
        "ledgers":ledgers,"packed_rows":packed_rows,"frames":agent.close()})
    );
}
