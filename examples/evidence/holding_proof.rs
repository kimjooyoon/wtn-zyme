use super::{Channel, host::run, judge::sha, score::num};
use serde_json::{Value, json};
use std::{fmt::Write, process::Command};

fn arithmetic(c: &mut Channel, code: &Value) -> String {
    let decoded = c.call(&json!([12, code]));
    let parts = decoded[1].as_array().unwrap();
    let [_, reads, body, outputs, pool, graph] = &parts[..] else {
        unreachable!()
    };
    assert_eq!(reads, &json!([]));
    assert_eq!(pool, &json!([]));
    assert!(graph[0] == 1 && graph[1] == 0);
    let nodes = graph[2].as_array().unwrap();
    let body = body.as_array().unwrap();
    assert_eq!(nodes.len(), body.len() + 2);
    assert_eq!(graph[3], json!([body.len(), body.len() + 1]));
    let max = u64::MAX;
    let mut q = String::from("(set-logic QF_LIA)\n");
    for i in 0..8 {
        writeln!(
            q,
            "(declare-const p{i} Int)\n(assert (and (<= 0 p{i}) (<= p{i} {max})))"
        )
        .unwrap();
    }
    let mut fail = vec![];
    for (i, row) in body.iter().enumerate() {
        let [op, x, y]: [u64; 3] = serde_json::from_value(row.clone()).unwrap();
        let node = &nodes[i];
        assert!(node[0] == 2 && node[1] == op && node[3] == 0);
        let sort = match num(&node[2]) {
            1 => "Int",
            4 => "Bool",
            _ => panic!(),
        };
        let rhs = if op == 1 || op == 10 {
            assert!(node[4] == x && node[5] == json!([]));
            if op == 1 {
                x.to_string()
            } else {
                assert!(x < 8);
                format!("p{x}")
            }
        } else {
            assert_eq!(node[5], json!([x, y]));
            assert!(x.max(y) < i as u64);
            let sym = match op {
                32 => {
                    fail.push(format!("(> v{i} {max})"));
                    "+"
                }
                35 => ">=",
                40 => "=",
                41 => "and",
                _ => panic!(),
            };
            format!("({sym} v{x} v{y})")
        };
        writeln!(q, "(define-fun v{i} () {sort} {rhs})").unwrap();
    }
    assert_eq!(outputs.as_array().unwrap().len(), 2);
    for (j, tag, ty) in [(0, 0, 1), (1, 9, 4)] {
        assert_eq!(outputs[j][0], tag);
        assert_eq!(
            nodes[body.len() + j],
            json!([3, tag, ty, 0, 0, [outputs[j][1]]])
        );
    }
    let (total, more) = (&outputs[0][1], &outputs[1][1]);
    let fails = fail.join(" ");
    writeln!(q,"(define-fun gross () Int (+ p4 p5 p6 p7))\n(define-fun advance () Bool (and (<= p0 p1) (= p2 1) (<= gross p3)))\n(define-fun fail () Bool (or {fails}))\n(assert (or (xor fail (> gross {max})) (and (not fail) (or (distinct v{total} gross) (xor v{more} advance)))))\n(check-sat)").unwrap();
    q
}
fn solve(query: &str, answer: &str) -> String {
    let out = run(Command::new("z3").args(["-in", "-T:10"]), query.as_bytes());
    assert_eq!(std::str::from_utf8(&out).unwrap().trim(), answer);
    sha(query.as_bytes())
}
pub(super) fn verify(c: &mut Channel, code: &Value, s: &Value) -> Value {
    let alt = c.call(&json!([19, s["alternate"]]));
    let q = c.call(&json!([27, code, alt[1]]));
    assert_eq!(q[1], 8);
    let mut job = s["job"].clone();
    let change = &s["mutant"];
    job[3][num(&change[0]) as usize] = change[1].clone();
    let mutant = c.call(&json!([19, job]))[1].clone();
    for (p, b) in [(code, true), (&mutant, false)] {
        assert_eq!(
            c.call(&json!([34, p, change[2], []]))[3],
            json!([1, [[0, 10], [5, b]]])
        );
    }
    let m = u64::MAX;
    for slot in 4..7 {
        let mut args = [2, 4, 1, m, 0, 0, 0, 0];
        args[slot] = m;
        args[slot + 1] = 1;
        let fault = c.call(&json!([34, code, args, []]));
        assert!(fault[3][0] == -1 && fault[3][1] == 7);
    }
    assert_eq!(
        c.call(&json!([34, code, [2, 4, 1, m, 0, 0, 0, m], []]))[3],
        json!([1, [[0, m], [5, true]]])
    );
    json!([
        solve(&arithmetic(c, code), "unsat"),
        solve(q[2].as_str().unwrap(), "unsat"),
        solve(&arithmetic(c, &mutant), "sat")
    ])
}
