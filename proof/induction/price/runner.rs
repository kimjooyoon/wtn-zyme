use serde_json::{Value, from_value, json};
use std::{
    collections::BTreeSet,
    env,
    fs::{File, read_to_string},
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

type Rows = Vec<Vec<u64>>;
type Label = (u64, u64, u64, u64, u64, Vec<u64>);

macro_rules! specialize {
    ($name:ident, $width:literal, [$(($op:literal,$a:literal,$b:literal)),+ $(,)?], [$(($tag:literal,$r:literal)),+ $(,)?]) => {
        fn $name() -> (Rows,Rows) {
            let roots = vec![$(vec![$tag,$r,0]),+];
            assert_eq!(roots.len(),$width);
            (vec![$(vec![$op,$a,$b]),+],roots)
        }
    };
}
include!("../../../src/agent/packed/tables.rs");

struct Channel {
    child: Child,
    frames: usize,
    left: u64,
}

impl Channel {
    fn open() -> Self {
        let child = Command::new(env::var_os("ZYME").unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            child,
            frames: 0,
            left: 65536,
        }
    }

    fn frame(&mut self, data: &[u8]) -> Vec<u8> {
        assert!(data.len() < 1 << 24);
        let send = self.child.stdin.as_mut().unwrap();
        send.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        send.write_all(data).unwrap();
        send.flush().unwrap();
        let recv = self.child.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        recv.read_exact(&mut size).unwrap();
        let n = u32::from_le_bytes(size) as usize;
        assert!((1..1 << 24).contains(&n));
        let mut buf = vec![0; n];
        recv.read_exact(&mut buf).unwrap();
        self.frames += 1;
        buf
    }

    fn ask(&mut self, q: Value) -> Value {
        let request = rmp_serde::to_vec(&q).unwrap();
        rmp_serde::from_slice(&self.frame(&request)).unwrap()
    }

    fn packed(&mut self, id: u8, data: &[u8]) -> Result<Vec<u64>, [u64; 2]> {
        let mut msg = vec![0x93, 51, id, 0xc6];
        msg.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        msg.extend(data);
        let r = self.frame(&msg);
        if !r.starts_with(&[0x93, 51, id, 0xc6]) {
            let (tag, code, at): (i8, u64, u64) = rmp_serde::from_slice(&r).unwrap();
            assert_eq!(tag, -1);
            return Err([code, at]);
        }
        assert_eq!(
            u32::from_be_bytes(r[4..8].try_into().unwrap()) as usize,
            r.len() - 8
        );
        let (words, tail) = r[8..].as_chunks::<8>();
        assert!(tail.is_empty());
        Ok(words.iter().copied().map(u64::from_le_bytes).collect())
    }

    fn tool(&mut self, mut q: Value) -> Value {
        q["tokens"] = json!(384);
        q["reserve"] = json!(512);
        if self.left == 65536 {
            q["remaining"] = json!(self.left);
        }
        let mut result = self.ask(json!([52, q]));
        assert_eq!(result[0], 52);
        let mut page = result[1].take();
        let left = page["left"].as_u64().unwrap();
        page["left"] = json!(self.left);
        let charge = serde_json::to_vec(&page.to_string()).unwrap().len() as u64 + 5;
        assert!(charge <= 384 && left >= 512);
        assert_eq!(left + charge, self.left);
        self.left = left;
        page["left"] = json!(left);
        page
    }

    fn finish(mut self) -> usize {
        drop(self.child.stdin.take());
        let mut tail = Vec::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut tail)
            .unwrap();
        assert!(tail.is_empty() && self.child.wait().unwrap().success());
        self.frames
    }
}

fn fetch(a: &mut Channel, file: &mut File) -> Vec<u8> {
    let shape = a.ask(json!([51]));
    assert_eq!(shape[0], 51);
    assert_eq!(shape[1], 1);
    assert_eq!(shape[2], 16777215);
    for group in [json!([67, 3]), json!([68, 3, 4])] {
        assert!(shape[4].as_array().unwrap().contains(&group));
    }
    let mut program = Vec::new();
    for id in [3usize, 4] {
        let b = a.ask(json!([29, id]));
        assert_eq!(b[0], 20);
        assert_eq!(b[2][0], 1);
        let desc = &shape[3][id];
        let key: Vec<u8> = from_value(desc[6].clone()).unwrap();
        assert_eq!(key.len(), 32);
        assert_eq!(
            b[1],
            key.iter().map(|v| format!("{v:02x}")).collect::<String>()
        );
        let src: Vec<u8> = from_value(b[2][3].clone()).unwrap();
        let plan = a.ask(json!([12, src]));
        let code: Rows = from_value(plan[1][2].clone()).unwrap();
        let roots: Rows = from_value(plan[1][3].clone()).unwrap();
        let dag = &plan[1][5];
        let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
        let reads = if id == 3 {
            json!([])
        } else {
            json!(["balance p"])
        };
        assert_eq!(plan, json!([12, [4, reads, code, roots, [], dag]]));
        assert_eq!(a.ask(json!([4, src])), json!([4, dag]));
        assert_eq!(dag, &json!([1, id - 3, dag[2], sinks]));
        let labels: Vec<Label> = from_value(json!(&dag[2].as_array().unwrap()[id - 3..])).unwrap();
        if id == 3 {
            assert_eq!(desc, &json!([3, 4, 2, 8, 0, 0, key]));
            let defs = b[2][2].as_array().unwrap();
            assert_eq!(defs.len(), 2);
            let sel = &defs[0][1];
            let acc = &defs[1][1];
            let top = &b[2][1];
            assert_eq!(sel, &json!([1, [4, 1, 1], 1, 0, [], sel[5], sel[6]]));
            assert_eq!(
                acc,
                &json!([1, [1, 1, 4], 1, 0, [defs[0][0]], acc[5], acc[6]])
            );
            assert_eq!(top, &json!([1, 0, [defs[1][0]], top[3]]));
            let select: Rows = from_value(sel[5].clone()).unwrap();
            let accumulate: Rows = from_value(acc[5].clone()).unwrap();
            let body: Rows = from_value(top[3].clone()).unwrap();
            let (native, outputs) = price_step();
            assert_eq!(native, code);
            assert_eq!(outputs, roots);
            writeln!(
                file,
                "def bundle : Source := ⟨{select:?},{accumulate:?},{body:?}⟩"
            )
            .unwrap();
            writeln!(file,"def packet : Zyme.Packet := ⟨(link bundle).getD [],{src:?},4,{code:?},{roots:?},{labels:?},{sinks:?}⟩").unwrap();
            writeln!(file, "def pricing : Table := ⟨{native:?},{outputs:?}⟩").unwrap();
            program = src;
        } else {
            assert_eq!(desc, &json!([4, 4, 5, 0, 4, 1, key]));
            assert_eq!(dag[2][0], json!([0, 0, 8, 1, "balance p", []]));
            let (native, outputs) = spend_step();
            assert_eq!(
                code.iter().filter(|r| r.as_slice() == [16, 0, 0]).count(),
                1
            );
            let projection: Rows = code
                .iter()
                .map(|r| {
                    if r.as_slice() == [16, 0, 0] {
                        vec![10, 3, 0]
                    } else {
                        r.clone()
                    }
                })
                .collect();
            assert_eq!(native, projection);
            assert_eq!(outputs, roots);
            writeln!(
                file,
                "def sample : Snapshot.Sample := ⟨{src:?},{code:?},{roots:?},{labels:?},{sinks:?}⟩"
            )
            .unwrap();
            writeln!(file, "def spending : Table := ⟨{native:?},{outputs:?}⟩").unwrap();
        }
    }
    program
}

include!("runner/trials.rs");
fn steps(a: &mut Channel, src: &[u8]) -> (usize, usize, usize) {
    let m = u64::MAX;
    let edges = [0, 1, 2, 19, 20, 255, 65536, m / 2, m - 1, m];
    let mut valid = Vec::new();
    let mut out = Vec::new();
    let mut failures = 0;
    let pack = |v: &[u64]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
    for c in edges {
        for s in edges {
            for x in edges {
                for flag in [0, 1] {
                    let row = [c, s, x, flag];
                    let ds = if flag == 1 { 0 } else { x };
                    if let (Some(cost), Some(stake)) = (c.checked_add(x), s.checked_add(ds)) {
                        valid.push(row);
                        out.push([cost, stake]);
                    } else {
                        let node = if c.checked_add(x).is_none() { 2 } else { 13 };
                        let trace = a.ask(json!([34, src, row, []]));
                        assert_eq!(trace[3], json!([-1, 7, node]));
                        assert_eq!(trace[2].as_array().unwrap().len(), node);
                        assert_eq!(a.packed(3, &pack(&row)), Err([7, 0]));
                        failures += 1;
                    }
                }
            }
        }
    }
    let words = a.packed(3, &pack(valid.as_flattened())).unwrap();
    assert_eq!(words, out.as_flattened());
    for i in [0, 1, 63, 64, 65, 127, valid.len() - 1] {
        let trace = a.ask(json!([34, src, valid[i], []]));
        assert_eq!(trace[3], json!([1, [[0, out[i][0]], [0, out[i][1]]]]));
        let mut bad = valid[..i + 1].to_vec();
        bad[i][3] = 2;
        assert_eq!(a.packed(3, &pack(bad.as_flattened())), Err([27, i as u64]));
    }
    (valid.len(), failures, pages(a, &valid[..130], &out[..130]))
}

fn limits(a: &mut Channel) {
    for (id, n, stride, width) in [(67, 1048575, 4, 16), (68, 299592, 20, 56)] {
        let mut data = vec![0; n * stride];
        data.extend(record(&(0, 0, vec![(1, 2)]), id == 68));
        assert_eq!(a.packed(id, &data), Err([4, ((n + 1) * width) as u64]));
    }
}

fn audit(file: &mut File, path: &std::path::Path) -> usize {
    let live = read_to_string(path).unwrap();
    let mut names = BTreeSet::new();
    let modules = [
        ("Native", include_str!("Native.lean")),
        ("PriceStep", include_str!("PriceStep.lean")),
        ("PriceLink", include_str!("PriceLink.lean")),
        ("GroupPrice", include_str!("GroupPrice.lean")),
        ("PriceBatch", include_str!("PriceBatch.lean")),
        ("PriceEvidence", include_str!("PriceEvidence.lean")),
        ("LivePrice", live.as_str()),
    ];
    let manifest: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    assert_eq!(manifest["kernel"].as_object().unwrap().len(), modules.len());
    for (module, content) in modules {
        let proofs = content
            .lines()
            .filter_map(|l| l.strip_prefix("theorem "))
            .map(|s| s.split_ascii_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(manifest["kernel"][module], json!(proofs));
        for name in proofs {
            assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            assert!(names.insert(format!("``Price.{name}")));
        }
    }
    let names = names.into_iter().collect::<Vec<_>>();
    writeln!(
        file,
        "run_cmd Snapshot.inspectProofs [{}]\nend Price",
        names.join(",")
    )
    .unwrap();
    names.len()
}

fn main() {
    let out = std::path::PathBuf::from(env::var_os("PRICE_CASES").unwrap());
    let mut file = File::create(&out).unwrap();
    let mut a = Channel::open();
    writeln!(file, "import PriceEvidence\nnamespace Price").unwrap();
    let src = fetch(&mut a, &mut file);
    let witnesses = trials(&mut a, &mut file);
    writeln!(file, "end Price\n{}", include_str!("Proofs.lean.in")).unwrap();
    let proofs = audit(&mut file, &out);
    let (success, overflow, pages) = steps(&mut a, &src);
    limits(&mut a);
    let frames = a.finish();
    println!(
        "{}",
        json!({"v":1,"scope":"price","proofs":proofs,"frames":frames,"observations":witnesses,"steps":[success,overflow],"pages":pages})
    );
}
