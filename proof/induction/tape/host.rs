use super::*;
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

type Access = [u64; 10];

struct Host {
    root: PathBuf,
    lines: String,
    reads: usize,
    previews: usize,
    commits: usize,
    denied: usize,
    published: usize,
}

impl Host {
    fn new(i: usize) -> Self {
        let root = PathBuf::from(env::var_os("TAPE_TMP").unwrap()).join(format!("book-{i}"));
        fs::create_dir(&root).unwrap();
        fs::File::create_new(root.join("market.deals")).unwrap();
        Self {
            root,
            lines: String::new(),
            reads: 0,
            previews: 0,
            commits: 0,
            denied: 0,
            published: 0,
        }
    }

    fn revision(&self) -> [u8; 32] {
        Sha256::digest(self.lines.as_bytes()).into()
    }

    fn execute(&self, scope: Option<Access>, data: &[u8]) -> Result<Vec<u8>, [i64; 3]> {
        let mut cmd = Command::new(env::var_os("TAPE_HOST").unwrap());
        cmd.arg(ID.to_string()).arg(&self.root);
        if let Some(args) = scope {
            cmd.args(args.map(|v| v.to_string()));
        }
        let mut proc = cmd
            .env("LINES_KEYS", self.root.join("keys"))
            .env("LINES_CACHE", self.root.join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin.take().unwrap().write_all(data).unwrap();
        let result = proc.wait_with_output().unwrap();
        if result.status.success() {
            assert!(result.stderr.is_empty());
            Ok(result.stdout)
        } else {
            assert_eq!(result.status.code(), Some(1));
            assert!(result.stdout.is_empty());
            Err(serde_json::from_slice(&result.stderr).unwrap())
        }
    }

    fn disk(&self) {
        assert!(fs::read(self.root.join("market.deals")).unwrap() == self.lines.as_bytes());
    }

    fn reject(&mut self, scope: Option<Access>, data: &[u8], code: i64, index: usize) {
        assert_eq!(
            self.execute(scope, data).err(),
            Some([-1, code, index as i64])
        );
        self.disk();
        self.denied += 1;
    }

    fn expect(&self, raw: &[u8], money: [u64; 4], body: &[u8]) {
        self.disk();
        assert_eq!(raw.len(), 64 + body.len());
        assert_eq!(raw[..32], self.revision());
        for (&chunk, n) in raw[32..64].as_chunks::<8>().0.iter().zip(money) {
            assert_eq!(u64::from_le_bytes(chunk), n);
        }
        assert!(raw[64..] == *body);
    }

    fn read(&mut self, qs: &[Event], rows: &[Receipt], mask: u16, sizes: &Widths) {
        let data = [vec![0], request(mask, qs)].concat();
        let answer = self.execute(None, &data).unwrap();
        self.expect(&answer, [0; 4], &expected(rows, mask, sizes));
        self.reads += 1;
    }

    fn append(&mut self, es: &[Event], rs: &[Receipt], mask: u16, sizes: &Widths, scope: Access) {
        let writes: Vec<_> = es
            .iter()
            .copied()
            .zip(rs)
            .enumerate()
            .filter_map(|(i, (e, r))| (e[0] > 1 && r[0] == 1).then_some((i, e)))
            .collect();
        let count = writes.len() as u64;
        let debit = writes.iter().map(|(_, e)| e[3]).sum::<u64>();
        let mut input = [vec![1], self.revision().to_vec(), request(mask, es)].concat();
        let want = expected(rs, mask, sizes);
        let preview = self.execute(Some(scope), &input).unwrap();
        self.expect(&preview, [scope[7], scope[9], debit, count], &want);
        self.previews += 1;
        input[0] = 3;
        if let Some(&(at, _)) = writes.iter().rfind(|(_, e)| e[3] > 0) {
            let mut low = scope;
            low[7] = debit - 1;
            self.reject(Some(low), &input, 18, at);
        }
        if count >= 2 {
            let mut low = scope;
            low[9] = count - 1;
            self.reject(Some(low), &input, 18, writes.last().unwrap().0);
        }
        let reply = self.execute(Some(scope), &input).unwrap();
        self.commits += 1;
        for &(_, e) in &writes {
            self.lines.push_str(&statement(e));
            self.lines.push('\n');
        }
        self.expect(
            &reply,
            [scope[7] - debit, scope[9] - count, debit, count],
            &want,
        );
        if count > 0 {
            self.reject(Some(scope), &input, 19, 0);
            input[0] = 1;
            self.reject(Some(scope), &input, 19, 0);
            self.published += writes.len();
        }
    }
}

fn statement([op, a, b, n]: Event) -> String {
    match op {
        2 => format!("deposit a{a} {n}"),
        3 => format!("grant a{a} {n}"),
        4 => format!("withdraw a{a} {n}"),
        5 => format!("offer c{b} a{a} {n}"),
        6 => format!("cancel c{b} a{a}"),
        7 => format!("pay a{a} a{b} {n}"),
        _ => unreachable!(),
    }
}

pub fn verify(cfg: &Value, cases: &[Sample], queries: &[Event], sizes: &Widths) -> Value {
    let scope: Access = from_value(cfg["host"]["access"].clone()).unwrap();
    let mut total = [0; 5];
    for (i, case) in cases.iter().enumerate() {
        let mut host = Host::new(i);
        let mut model = Engine::default();
        let split = cfg["host"]["split"][i].as_u64().unwrap() as usize;
        let cut = cfg["host"]["mask"][i].as_u64().unwrap() as u16;
        host.reject(None, &[], 9, 0);
        host.reject(None, &[2], 12, 0);
        host.reject(None, &[1], 18, 0);
        host.reject(Some(scope), &[3, 0], 9, 1);
        host.reject(None, &[0, 1, 0, 0], 25, 0);
        host.reject(None, &[0, 2, 0], 27, 0);
        host.reject(
            None,
            &[vec![0], request(1, &[[0, 0, 0, 0], [3, 0, 0, 2]])].concat(),
            18,
            1,
        );
        for (range, mask) in [(0..split, cut), (split..case.events.len(), 2047)] {
            let events = &case.events[range.clone()];
            host.append(events, &case.receipts[range], mask, sizes, scope);
            for &e in events {
                model.apply(e).unwrap();
            }
            let current: Vec<_> = queries.iter().map(|&e| model.observe(e)).collect();
            host.read(queries, &current, cut, sizes);
        }
        host.read(queries, &case.queried, 2047, sizes);
        assert_eq!(host.published, case.writes.len());
        let counts = [
            host.reads,
            host.previews,
            host.commits,
            host.denied,
            host.published,
        ];
        for (sum, value) in total.iter_mut().zip(counts) {
            *sum += value
        }
    }
    let [reads, previews, commits, rejections, writes] = total;
    json!({"reads":reads,"previews":previews,"commits":commits,"rejections":rejections,"writes":writes})
}
