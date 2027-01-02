mod append;
mod bench;
mod bundle;
mod claims;
mod delivery;
mod disk;
mod families;
mod feedback;
mod guards;
mod held;
mod holding_proof;
mod host;
mod inputs;
mod joined;
mod judge;
mod ledger;
mod lifecycle;
mod pages;
mod pattern;
mod quotes;
mod reconnect;
mod reuse;
mod scans;
mod score;
mod selected;
mod stream;
mod supply;

use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Channel {
    proc: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Channel {
    fn new(cmd: &mut Command) -> Self {
        let mut proc = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = proc.stdin.take().unwrap();
        let output = BufReader::new(proc.stdout.take().unwrap());
        Self {
            proc,
            input,
            output,
        }
    }
    fn call(&mut self, request: &Value) -> Value {
        self.measured(request).0
    }
    fn measured(&mut self, request: &Value) -> (Value, usize) {
        let mut frame = serde_json::to_vec(request).unwrap();
        frame.push(b'\n');
        self.input.write_all(&frame).unwrap();
        let mut row = String::new();
        assert_ne!(self.output.read_line(&mut row).unwrap(), 0);
        (serde_json::from_str(&row).unwrap(), frame.len() + row.len())
    }
    fn finish(mut self) {
        drop(self.input);
        assert!(self.proc.wait().unwrap().success());
    }
}
fn file(name: &str) -> Value {
    serde_json::from_slice(&fs::read(name).unwrap()).unwrap()
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "22") {
        println!("{}", stream::run(if args.len() == 1 { 31 } else { 1 }));
        return;
    }
    if args.first().is_some_and(|a| a == "71") {
        println!("{}", bundle::run(if args.len() == 1 { 31 } else { 1 }));
        return;
    }
    if args.first().is_some_and(|a| a == "741") {
        println!("{}", claims::profile::measure(&args[1]));
        return;
    }
    if args.first().is_some_and(|a| a == "52") {
        println!("{}", pages::run(&args[1..]));
        return;
    }
    let z = env::var("ZYME").unwrap_or_else(|_| "target/release/wtn-zyme".into());
    let mut c = Channel::new(Command::new(&z).arg("0"));
    let result = match args[0].as_str() {
        "6" if args.len() == 3 && args[1] == "source" => ledger::emit(&mut c, &args[2]),
        "6" => ledger::run(&mut c, &args[1]),
        "7" => guards::check(&mut c),
        "8" if args.get(1).is_some_and(|x| x == "plan") => disk::plans(&mut c),
        "8" if args.get(1).is_some_and(|x| x == "retained") => {
            disk::retained::collect(&mut c, if args.len() == 2 { 31 } else { 1 })
        }
        "8" if args.get(1).is_some_and(|x| x == "cycle") => {
            disk::cycle::collect(&mut c, if args.len() == 2 { 31 } else { 1 })
        }
        "8" if args.get(1).is_some_and(|x| x == "period") => {
            let (cycle, period) = disk::cycle::joint(&mut c, if args.len() == 2 { 31 } else { 1 });
            json!({"cycle":cycle,"period":period})
        }
        "8" if args.get(1).is_some_and(|x| x == "fold") => {
            disk::fold::collect(if args.len() == 2 { 31 } else { 1 })
        }
        "8" if args.get(1).is_some_and(|x| x == "paired") => disk::paired::collect(&file(&args[2])),
        "8" if args.get(1).is_some_and(|x| x == "series") => disk::series(&mut c),
        "8" if args.get(1).is_some_and(|x| x == "program") => joined::program::full(&mut c),
        "8" if args.get(1).is_some_and(|x| x == "append") => append::bench(&mut c),
        "8" => disk::bench(&mut c),
        "74" => joined::check(&mut c),
        "76" => joined::check_view(&mut c),
        "78" => joined::program::check(&mut c),
        "79" => joined::program::scope(&mut c),
        "65" => supply::check(&mut c),
        "66" => delivery::check(&mut c, args.get(1).is_some_and(|s| s == "smoke")),
        "643" => inputs::run(&mut c),
        "750" => reconnect::run(&mut c),
        "650" => quotes::run(&mut c),
        "676" => claims::run(&mut c),
        "9" => bench::run(&mut c, &z, &args[1]),
        "12" => score::run(&mut c, &args[1]),
        "10" => feedback::loopback(),
        "11" => feedback::stream(&mut c),
        "14" => feedback::activate(),
        "16" if args.get(1).is_some_and(|x| x == "replay") => lifecycle::cases(&mut c),
        "16" => {
            let mut r = lifecycle::cases(&mut c);
            r["offers"] = scans::offers(&mut c);
            r
        }
        "18" => scans::holdings(&mut c),
        "17" => lifecycle::boundary(&mut c),
        "97" => judge::run(&mut c, &args[1]),
        "34" => pattern::run(&mut c),
        "610" => reuse::run(&mut c),
        "627" => reuse::probe::run(&mut c),
        "637" => selected::run(&mut c),
        "5" => {
            let mut request = vec![json!(37)];
            request.extend_from_slice(file("ci/3.json").as_array().unwrap());
            let request = Value::Array(request);
            let r = c.call(&request);
            assert_eq!(r[0], 37);
            assert_eq!(r[1], 1);
            assert_eq!(r[2].as_array().unwrap().len(), 2);
            assert!(!r[2][0][3].is_null() && r[2][1][3].is_null());
            assert_eq!(r[3][2][3], request[1]);
            let before = c.call(&json!([25]));
            assert_eq!(before, json!([25, 16]));
            r
        }
        _ => panic!(),
    };
    c.finish();
    println!("{result}");
}
