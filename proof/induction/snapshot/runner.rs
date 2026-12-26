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

include!("runner/oracle.rs");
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
