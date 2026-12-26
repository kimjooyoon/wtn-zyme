use serde_json::{Value, from_value, json};
use std::{collections::BTreeSet, env, fs};
use wtn_zyme::{Agent, Fault, Kernel, Plan, compile};

type R<T> = Result<T, Fault>;
const LANES: usize = 64;
#[repr(align(128))]
struct Block([u64; LANES]);
mod arm {
    include!(env!("LANE_ARM"));
}

struct Evidence {
    text: String,
    proofs: BTreeSet<String>,
    packets: usize,
    samples: usize,
    masks: usize,
    bias: usize,
    shuffles: usize,
    batches: usize,
    rows: usize,
    errors: usize,
    collision: Vec<usize>,
}

impl Evidence {
    fn open() -> Self {
        Self {
            text: "import FaultOrder\nnamespace Lanes\n".into(),
            proofs: BTreeSet::new(),
            packets: 0,
            samples: 0,
            masks: 0,
            bias: 0,
            shuffles: 0,
            batches: 0,
            rows: 0,
            errors: 0,
            collision: vec![],
        }
    }

    fn fact(&mut self, name: String, decl: String) {
        assert!(self.proofs.insert(name.clone()));
        self.text.push_str(&format!("theorem {name} : {decl}\n"));
    }

    fn packet(&mut self, agent: &mut Agent, job: Vec<Vec<u64>>) -> (usize, Plan) {
        type Label = (u64, u64, u64, u64, u64, Vec<u64>);
        let index = self.packets;
        let res = agent.request(&json!([19, [1, 0, [], job]])).unwrap();
        let src: Vec<u8> = from_value(res[1].clone()).unwrap();
        let plan = compile(&src).unwrap();
        let arity = plan.arity();
        assert_eq!(res, json!([19, src, arity, [], 0, []]));
        let artifact = plan.artifact();
        let dag = plan.graph();
        assert_eq!(
            agent.request(&json!([12, src])).unwrap(),
            json!([12, artifact])
        );
        assert_eq!(agent.request(&json!([4, src])).unwrap(), json!([4, dag]));
        let code: Vec<Vec<u64>> = from_value(artifact[2].clone()).unwrap();
        let roots: Vec<Vec<u64>> = from_value(artifact[3].clone()).unwrap();
        let graph: Vec<Label> = from_value(dag[2].clone()).unwrap();
        let sinks: Vec<u64> = from_value(dag[3].clone()).unwrap();
        assert_eq!(artifact, json!([4, [], code, roots, [], dag]));
        assert_eq!(dag, json!([1, 0, graph, sinks]));
        self.text.push_str(&format!("def p{index} : Zyme.Packet := ⟨{job:?},{src:?},{arity},{code:?},{roots:?},{graph:?},{sinks:?}⟩\n"));
        self.fact(
            format!("certificate{index}"),
            format!("Valid p{index} := valid (by decide +kernel)"),
        );
        self.packets += 1;
        (index, plan)
    }

    fn sample(
        &mut self,
        packet: usize,
        args: &[Vec<u64>],
        old: &[u64],
        actual: &[u64],
        failure: Option<usize>,
    ) {
        let i = self.samples;
        let groups = args.chunks_exact(LANES).collect::<Vec<_>>();
        let tail = args.chunks_exact(LANES).remainder();
        let err = failure
            .map(|j| format!("some {j}"))
            .unwrap_or("none".into());
        self.text.push_str(&format!(
            "def obs{i} : Sample := ⟨{groups:?},{tail:?},{old:?},{actual:?},{err}⟩\n"
        ));
        self.fact(
            format!("capture{i}"),
            format!(
                "confirmed p{packet} obs{i} := confirm certificate{packet} (by decide +kernel)"
            ),
        );
        self.samples += 1;
    }

    fn finish(mut self) -> Value {
        let here = "proof/induction/lanes";
        let spec: Value =
            serde_json::from_str(&fs::read_to_string(format!("{here}/scope.json")).unwrap())
                .unwrap();
        let live = self.proofs.len();
        for (unit, expected) in spec["kernel"].as_object().unwrap() {
            let source = fs::read_to_string(format!("{here}/{unit}.lean")).unwrap();
            let names = source
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|s| s.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(json!(names), *expected);
            for name in names {
                assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                assert!(self.proofs.insert(name.into()));
            }
        }
        let names = self
            .proofs
            .iter()
            .map(|n| format!("``Lanes.{n}"))
            .collect::<Vec<_>>();
        self.text
            .push_str(&format!("run_cmd audit [{}]\nend Lanes\n", names.join(",")));
        fs::write(env::var_os("LANE_CASES").unwrap(), self.text).unwrap();
        json!({"v":1,"scope":"lanes","kernel":{"theorems":names.len(),"live":live,"packets":self.packets,"batches":self.samples},
            "neon":{"checked":self.masks,"bias":self.bias,"shuffle":self.shuffles},
            "rust":{"batches":self.batches,"rows":self.rows,"faults":self.errors,"collision":self.collision}})
    }
}

include!("runner/lanes.rs");
fn operands(op: u64) -> Vec<Vec<u64>> {
    let mut ns = vec![vec![10, 1], vec![10, 0]];
    let mut root = 48;
    match op {
        41 | 42 | 46 => {
            ns.extend([vec![35, 1, 0], vec![40, 1, 0], vec![op, 2, 3]]);
            root = 54;
        }
        45 => ns.extend([vec![35, 1, 0], vec![45, 2, 0]]),
        _ => {
            ns.push(vec![op, 1, 0]);
            if op == 35 || op == 40 {
                root = 54;
            }
        }
    }
    let end = ns.len() as u64 - 1;
    ns.extend([vec![48, 0], vec![root, end]]);
    ns
}

fn matrix(e: &mut Evidence, a: &mut Agent) {
    for op in 32u64..=46 {
        let (idx, p) = e.packet(a, operands(op));
        let mut k = p.kernel().unwrap();
        assert_eq!(p.arity(), 2);
        assert_eq!(k.width(), 2);
        assert_eq!(p.artifact()[2][0], json!([10, 1, 0]));
        for n in [0usize, 1, 7, 8, 9, 63, 64, 65, 127, 128, 129, 193] {
            let good = (0..n)
                .map(|j| vec![17 + j as u64, 1 + (j % 17) as u64])
                .collect::<Vec<_>>();
            let record = if op == 45 { n == 65 } else { n == 7 };
            assert_eq!(compare(e, idx, &p, &mut k, &good, record), None);
            if n == 0 {
                continue;
            }
            let bad = match op {
                32 | 34 => vec![u64::MAX, 2],
                33 => vec![0, 1],
                38 | 39 => vec![u64::MAX, 0],
                _ => vec![u64::MAX, 1],
            };
            let mut xs = good.clone();
            let j = match n {
                129 => 128,
                128 => 65,
                127 => 64,
                _ => n - 1,
            };
            xs[j] = bad.clone();
            xs[n - 1] = bad;
            let expected = if matches!(op, 32..=34 | 38 | 39) {
                Some(j)
            } else {
                None
            };
            assert_eq!(
                compare(e, idx, &p, &mut k, &xs, op == 38 && n == 64),
                expected
            );
            if expected.is_some() {
                assert_eq!(
                    k.apply(&xs[j]).unwrap_err(),
                    scalar(&p, &xs[j]).unwrap_err()
                );
                assert_eq!(compare(e, idx, &p, &mut k, &good, false), None);
            }
        }
        let mut old = [9; 2];
        assert_eq!(k.batch(&[1], &mut old), Err((25, 1)));
        assert_eq!(old, [9, 9]);
        assert_eq!(k.batch(&[1, 2, 3, 4], &mut old), Err((25, 4)));
        assert_eq!(old, [9, 9]);
    }
}

fn reused(e: &mut Evidence, a: &mut Agent) {
    for n in [31, 32, 33, 65] {
        let mut ns = vec![vec![10, 0], vec![10, 1]];
        for j in 2..n {
            ns.push(vec![
                if j % 2 == 0 { 32 } else { 33 },
                j - 1 - u64::from(j == 2),
                1,
            ]);
        }
        ns.extend([vec![48, 2], vec![48, n - 1]]);
        let (i, p) = e.packet(a, ns);
        assert_eq!(p.artifact()[2].as_array().unwrap().len(), n as usize);
        let mut k = p.kernel().unwrap();
        let good = (0..193)
            .map(|j| vec![u64::MAX - 400 - j, 17 + j])
            .collect::<Vec<_>>();
        for j in [0usize, 7, 8, 63, 64, 65, 127, 128, 191, 192] {
            let mut xs = good.clone();
            xs[j][0] = u64::MAX;
            assert_eq!(compare(e, i, &p, &mut k, &xs, j == 7 && n == 32), Some(j));
            assert_eq!(compare(e, i, &p, &mut k, &good, false), None);
        }
    }
}

fn bias(e: &mut Evidence, a: &mut Agent) {
    let (i, p) = e.packet(
        a,
        vec![vec![10, 0], vec![1, 17], vec![32, 0, 1], vec![48, 2]],
    );
    let mut k = p.kernel().unwrap();
    for len in [7usize, 8, 9, 17, 64, 65, 129] {
        for at in 0..=len {
            let mut xs = (0..len).map(|x| vec![x as u64]).collect::<Vec<_>>();
            if at < len {
                xs[at][0] = u64::MAX - 16;
            }
            assert_eq!(
                compare(e, i, &p, &mut k, &xs, len == 17 && at == 13),
                (at < len).then_some(at)
            );
        }
    }
}

fn multi(e: &mut Evidence, a: &mut Agent) {
    let (index, p) = e.packet(
        a,
        vec![
            vec![10, 0],
            vec![10, 1],
            vec![32, 0, 1],
            vec![48, 2],
            vec![48, 2],
        ],
    );
    let mut k = p.kernel().unwrap();
    assert_eq!(
        compare(e, index, &p, &mut k, &vec![vec![21, 13]; 128], true),
        None
    );
    let (i, p) = e.packet(
        a,
        vec![
            vec![10, 1],
            vec![10, 0],
            vec![10, 2],
            vec![32, 1, 0],
            vec![33, 3, 2],
            vec![35, 3, 2],
            vec![48, 4],
            vec![54, 5],
            vec![48, 3],
        ],
    );
    let mut k = p.kernel().unwrap();
    let good = vec![vec![21, 13, 23]; 132];
    for j in [0usize, 2, 63, 64, 65, 127, 128, 131] {
        let mut xs = good.clone();
        xs[j][2] = 100;
        assert_eq!(compare(e, i, &p, &mut k, &xs, j == 65), Some(j));
        assert_eq!(compare(e, i, &p, &mut k, &good, false), None);
    }
}
fn main() {
    let mut e = Evidence::open();
    let mut a = Agent::open(None).unwrap();
    direct(&mut e);
    mixed(&mut e, &mut a);
    matrix(&mut e, &mut a);
    reused(&mut e, &mut a);
    bias(&mut e, &mut a);
    multi(&mut e, &mut a);
    println!("{}", e.finish());
}
