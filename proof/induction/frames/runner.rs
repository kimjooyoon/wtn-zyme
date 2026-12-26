mod cases;
#[path = "../feedback/fixtures.rs"]
mod fixtures;
mod witness;

use cases::{Proof, Sample};
use serde_json::{Value, from_str, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};
use witness::Kernel;

type Input = Result<Vec<u64>, (u32, usize)>;

struct Session {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Session {
    fn open() -> Self {
        let mut child = Command::new(env::var_os("ZYME").unwrap())
            .arg("0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, output }
    }

    fn ask(&mut self, frame: Value) -> Value {
        let input = self.child.stdin.as_mut().unwrap();
        writeln!(input, "{frame}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0);
        from_str(&line).unwrap()
    }

    fn close(mut self) {
        drop(self.child.stdin.take());
        assert_eq!(self.output.read_line(&mut String::new()).unwrap(), 0);
        assert!(self.child.wait().unwrap().success());
    }
}

struct Program {
    spec: Value,
    frame: Value,
    ids: Vec<u8>,
    default: u8,
}

impl Program {
    fn compile(agent: &mut Session, spec: Value) -> Self {
        let width = spec[1].as_u64().unwrap();
        let seed = spec[2].as_array().unwrap().len();
        let mask = spec[3].as_u64().unwrap();
        let view = spec[4].as_u64().unwrap();
        let credit = view % 2 == 1 && matches!(mask, 4 | 8 | 12);
        let default = if credit { 4 } else { 2 };
        let ids: Vec<u8> = (0..8).filter(|i| *i != 4 || credit).collect();
        let frame = agent.ask(json!([39, spec]));
        assert_eq!(frame.as_array().unwrap().len(), 4);
        assert_eq!(frame[0], 39);
        let graph = &frame[3];
        assert_eq!(graph[1], json!([width, seed, mask, view]));
        assert_eq!(
            &graph.as_array().unwrap()[3..],
            &[json!(ids), json!(default)]
        );
        Self {
            spec,
            frame,
            ids,
            default,
        }
    }

    fn packet(&self, agent: &mut Session) -> (Value, Value) {
        let job = agent.ask(json!([19, self.spec[5]]));
        let src = &job[1];
        assert_eq!(job, json!([19, self.frame[2][6][3], job[2], [], 0, []]));
        let code = agent.ask(json!([12, src]));
        let plan = &code[1];
        let dag = &self.frame[3][2];
        assert_eq!(code, json!([12, [plan[0], [], plan[2], plan[3], [], dag]]));
        assert_eq!(agent.ask(json!([4, src])), json!([4, dag]));
        assert_eq!(&dag.as_array().unwrap()[..2], &[1, 0]);
        (job, code)
    }

    fn execute(&self, agent: &mut Session, rows: &Value) -> Value {
        let result = agent.ask(json!([41, self.spec, rows]));
        let failed = result[0] == -1;
        if failed {
            assert_eq!(
                result,
                json!([-1, result[1], rows.as_array().unwrap().len() - 1])
            );
            assert!(result[1].is_u64());
        } else {
            assert_eq!(result.as_array().unwrap().len(), 7);
            assert_eq!(result[0], 41);
            assert_eq!(result[3], rows.as_array().unwrap().len());
            assert_eq!(result[6], self.default);
        }
        for id in &self.ids {
            let actual = agent.ask(json!([40, self.frame[1], self.frame[2], id, rows]));
            let mut expected = result.clone();
            if !failed {
                expected[6] = json!(id)
            }
            assert_eq!(actual, expected);
        }
        result
    }
}

fn main() {
    let mut args = env::args().skip(1);
    let direct = match args.next().unwrap().as_str() {
        "0" => false,
        "1" => true,
        _ => unreachable!(),
    };
    let path = args.next().unwrap();
    let select = args
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().unwrap());
    assert!(args.next().is_none());
    let samples = if direct {
        cases::direct()
    } else {
        cases::adaptive()
    };
    let mut sink = Kernel::new(direct);
    let mut agent = Session::open();
    let (mut checks, mut executions, mut faults, mut misses) = (0, 0, 0, 0);
    let mut evidence = None;
    for (key, Sample { spec, rows, kind }) in samples.iter().enumerate() {
        let visible = Program::compile(&mut agent, spec.clone());
        let (job, code) = visible.packet(&mut agent);
        sink.packet(key, *kind, spec, &job, &code);
        let mut hidden_spec = spec.clone();
        hidden_spec[4] = json!(spec[4].as_u64().unwrap() + 2);
        let hidden = Program::compile(&mut agent, hidden_spec);
        assert_eq!(hidden.ids, visible.ids);
        assert_eq!(hidden.default, visible.default);
        assert_eq!(hidden.frame[3][2], visible.frame[3][2]);
        assert_eq!(hidden.frame[2][6], visible.frame[2][6]);
        assert_ne!(hidden.frame[1], visible.frame[1]);
        misses += usize::from(*kind == Proof::Necessary);
        for batch in rows {
            assert!(!batch.as_array().unwrap().is_empty());
            let baseline = visible.execute(&mut agent, batch);
            let silent = hidden.execute(&mut agent, batch);
            let mut expected = baseline.clone();
            if baseline[0] == -1 {
                faults += 1
            } else {
                assert_eq!(baseline[4], baseline[5].as_array().unwrap().len());
                expected[5] = json!([]);
            }
            assert_eq!(silent, expected);
            sink.case(checks, key, *kind, spec, batch, &baseline);
            if select == Some(checks) {
                evidence = Some(json!([checks, key, baseline]));
            }
            checks += 1;
            executions += visible.ids.len();
        }
    }
    agent.close();
    assert_eq!(select.is_some(), evidence.is_some());
    fs::write(path, sink.finish()).unwrap();
    let mut report = json!({"packets":samples.len(),"kernel_cases":checks,"variants_checked":executions,"hidden_variants":executions,"faults":faults});
    if direct {
        report["direct"] = json!(samples.len() - misses);
        report["counterexamples"] = json!(misses);
    }
    if let Some(row) = evidence {
        report["evidence"] = row
    }
    println!("{report}");
}
