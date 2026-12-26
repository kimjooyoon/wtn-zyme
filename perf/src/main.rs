use deals::{Ledger, Phase, Place, Purse};
use lines::{Document, Text, name};
use std::{
    hint::black_box,
    io::{self, Write},
    time::Instant,
};
use wtn_zyme::{
    book::Event,
    flow::{Flow, Row},
};
#[cfg(feature = "meter")]
mod meter;
#[cfg(not(feature = "meter"))]
mod meter {
    pub fn reset() -> usize {
        0
    }
    pub fn peak(_: usize) -> usize {
        0
    }
}
fn rss() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let path = std::fs::read_to_string("/proc/self/status").unwrap();
        path.lines()
            .find(|l| l.starts_with("VmHWM:"))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap()
            * 1024
    }
    #[cfg(not(target_os = "linux"))]
    unsafe {
        let mut r = std::mem::zeroed::<libc::rusage>();
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, &mut r), 0);
        r.ru_maxrss as u64
    }
}
fn event(k: u64, i: u64, salt: u64) -> Event {
    let id = |j: u64| (j * 40503 + salt) & 65535;
    let q = i >> 3;
    let a = id(q * 2);
    let b = id(q * 2 + 1);
    let n = 10 + ((i + salt) * 1117) % 127;
    match k {
        0 => [2 + (i & 1), id(i), 0, n],
        3 => {
            let a = (i / 6 + salt) % 64;
            match i % 6 {
                0 => [2, a, 0, 100],
                1 => [3, a, 0, 3],
                2 => [5, a, i / 6, 50],
                3 => [6, a, i / 6, 0],
                4 => [7, a, (a + 1) % 64, 21],
                _ => [4, a, 0, 10],
            }
        }
        1 | 2 => match i & 7 {
            0 => [2, a, 0, 500 + n],
            1 => [3, a, 0, 21],
            2 => [5, a, q, 42 + n],
            3 => [1, a, q, 0],
            4 => [6, a, q, 0],
            5 => [7, a, b, 2 + n],
            6 => [4, a, 0, n],
            _ => [0, b, 0, 0],
        },
        _ => unreachable!(),
    }
}
fn original(k: u64, rows: impl Iterator<Item = Event>, mut emit: impl FnMut(&[u64])) {
    let audit = deals::TOOL
        .questions
        .iter()
        .find(|q| q.name == "audit")
        .unwrap()
        .answer;
    let mut doc = Ledger::new(Text::Memory(String::new()));
    let mut offset = 0;
    for [op, a, b, n] in rows {
        let line = match op {
            0 | 1 => None,
            2 => Some(format!("deposit a{a} {n}")),
            3 => Some(format!("grant a{a} {n}")),
            4 => Some(format!("withdraw a{a} {n}")),
            5 => Some(format!("offer c{b} a{a} {n}")),
            6 => Some(format!("cancel c{b} a{a}")),
            7 => Some(format!("pay a{a} a{b} {n}")),
            _ => unreachable!(),
        };
        if let Some(line) = line {
            doc.add(offset, &line).unwrap();
            offset += line.len() as u64 + 1;
        }
        if matches!(k, 0 | 2) {
            let v = audit(&doc, "").unwrap();
            let p = &v["places"];
            emit(&[
                1,
                v["issued"].as_u64().unwrap(),
                p["people"].as_u64().unwrap(),
                p["held"].as_u64().unwrap(),
                p["fees"].as_u64().unwrap(),
                p["expired"].as_u64().unwrap(),
                p["withdrawn"].as_u64().unwrap(),
                u64::from(v["adds_up"].as_bool().unwrap()),
            ]);
        } else {
            let p = doc.purse(&Place::Person(name!("a{a}")));
            let t = if op == 7 {
                doc.purse(&Place::Person(name!("a{b}")))
            } else {
                Purse::default()
            };
            let (phase, r) = if matches!(op, 1 | 5 | 6) {
                let c = doc.find(&name!("c{b}")).unwrap();
                (
                    match c.phase {
                        Phase::Offered => 1,
                        Phase::Cancelled => 2,
                        _ => unreachable!(),
                    },
                    c.reward,
                )
            } else {
                (0, Purse::default())
            };
            let f = doc.purse(&Place::Fees);
            emit(&[
                1,
                p.free,
                p.earned,
                phase,
                r.free,
                r.earned,
                t.free,
                t.earned,
                f.free,
                f.earned,
                doc.purse(&Place::Withdrawn).earned,
            ])
        }
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let [k, backend, n, seed, dump]: [u64; 5] = args
        .by_ref()
        .take(5)
        .map(|s| s.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let image = args.next();
    assert!(args.next().is_none() && (image.is_none() || backend > 0));
    assert!(k < 4 && (1..=65536).contains(&n) && seed <= 65535 && backend <= 8);
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let mut digest = 0u64;
    let mut count = 0;
    let mut emit = |row: &[u64]| {
        count += 1;
        for &v in row {
            digest = digest.rotate_left(7) ^ v;
            if dump == 1 {
                stdout.write_all(&v.to_le_bytes()).unwrap()
            }
        }
    };
    let base = meter::reset();
    let start = Instant::now();
    let plan = (backend > 0).then(|| {
        if let Some(path) = &image {
            let (flow, variant) = Flow::load(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(variant as u64 + 1, backend);
            return flow;
        }
        let spec = [
            include_str!("../../streams/0.json"),
            include_str!("../../streams/1.json"),
            include_str!("../../streams/5.json"),
            include_str!("../../streams/1.json"),
        ][k as usize];
        Flow::compile(&serde_json::from_str(spec).unwrap()).unwrap()
    });
    let setup = start.elapsed().as_nanos();
    let setup_peak = meter::peak(base);
    let initial = meter::reset();
    let start = Instant::now();
    let rows = (0..n).map(|i| event(k, i, seed));
    let mut space = 0;
    if let Some(plan) = &plan {
        let result = plan
            .execute(
                (backend - 1) as u8,
                rows.map(|e| Ok(Row::Event(e))),
                |_, _, row| {
                    emit(row);
                    Ok(())
                },
            )
            .unwrap();
        space = result.memory;
        black_box(result);
    } else {
        original(k, rows, emit)
    }
    let ns = start.elapsed().as_nanos();
    let heap = meter::peak(initial);
    let whole = meter::peak(base).max(setup_peak);
    assert_eq!(count, n);
    if dump == 0 {
        writeln!(
            stdout,
            "[{ns},{heap},{},{digest},{setup},{whole},{space}]",
            rss()
        )
        .unwrap()
    }
}
