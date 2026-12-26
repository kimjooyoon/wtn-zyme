mod boundary;
#[path = "../ordered/wire.rs"]
mod wire;

use boundary::CAP;
use serde_json::{Value, from_slice, json, to_vec};
use std::{env, fs, sync::OnceLock};

type Host = wire::Wire<{ 1 << 22 }>;

fn table() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| from_slice(include_bytes!("../../../streams/target.json")).unwrap())
}

fn pin(v: &Value) -> String {
    wire::sha(&to_vec(&(1, table(), v)).unwrap())
}

fn main() {
    let mut options = env::args().skip(1);
    let full = options.next().unwrap() == "1";
    let header = match options.next().unwrap().as_str() {
        "5" => 5,
        "0" => 0,
        _ => panic!(),
    };
    let select = options
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().unwrap());
    let trace = env::var_os("REPACK_TRACE");
    let mut host = Host::open();
    assert_eq!(host.ask(json!([44])), json!([44, table()]));
    let mut source = String::from("import Witness\nopen Repack\n");
    let mut names = vec![];
    let mut counts = [0usize; 3];
    let mut first = Value::Null;
    let mut sample = Value::Null;
    let mut pins = vec![];
    let mut rows = vec![];
    for id in 0..16 {
        if !full && ![3, 4, 13, 14].contains(&id) {
            continue;
        }
        let row = boundary::run(&mut host, 11 + id % 2, CAP - 6 + id / 2);
        if !row.matches(header) && first.is_null() {
            first = row.summary.clone();
        }
        let fields = row.summary.as_array().unwrap();
        pins.push(json!([&fields[..8], &fields[10..]]));
        if select == Some(id) {
            sample = row.summary.clone();
        }
        rows.push(row.summary.clone());
        counts[match row.op {
            46 => 0,
            58 => 1,
            0 => 2,
            _ => unreachable!(),
        }] += 1;
        if trace.is_some() {
            row.statement(id, header, &mut source);
            names.push(format!("``sample{id}"));
        }
    }
    assert!(select.is_none() || !sample.is_null());
    let calls = host.calls;
    drop(host);
    if !first.is_null() {
        println!(
            "{}",
            json!({"ok":false,"header":header,"selection":counts,"first":first})
        );
        std::process::exit(1);
    }
    if let Some(path) = trace {
        source.push_str(&format!("run_cmd Rewards.audit [{}]\n", names.join(",")));
        fs::write(path, source).unwrap();
    }
    println!(
        "{}",
        json!({"header":header,"cases":counts.iter().sum::<usize>(),"selection":counts,"calls":calls,"pins":wire::sha(&to_vec(&pins).unwrap()),"rows":rows,"evidence":sample})
    );
}
