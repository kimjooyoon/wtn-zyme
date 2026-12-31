use super::*;
use crate::{award::DISCOVERY, compile};

fn model() -> String {
    let plan = compile(DISCOVERY).unwrap();
    assert_eq!(
        (plan.arity(), plan.effects(), plan.reads().len()),
        (16, 0, 0)
    );
    let mut q = Query::new(plan.arity());
    let nodes = q.source(&plan, false);
    let faults = nodes
        .iter()
        .map(|n| n.fail.as_str())
        .filter(|f| *f != "false")
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(q.text, "(define-fun error () Bool (or {faults}))").unwrap();
    assert_eq!(plan.graph.roots.len(), 4);
    for (root, name) in plan
        .graph
        .roots
        .iter()
        .copied()
        .zip(["decision", "gross", "fee", "net"])
    {
        assert_eq!((root[0], root[2]), (0, 0));
        let idx = root[1];
        writeln!(q.text, "(define-fun {name} () {BV} {})", nodes[idx].expr).unwrap();
    }
    q.text.insert_str(
        0,
        r#"(set-logic QF_LIA)
(declare-const unit Int)
(declare-const spent Int)
(declare-const cap Int)
(declare-const reserve Int)
(define-fun inrange ((x Int)) Bool (and (<= 0 x) (<= x 18446744073709551615)))
(define-fun ceiling () Int (ite (<= cap reserve) cap reserve))
(define-fun total () Int (+ spent unit))
(assert (and (inrange spent) (inrange cap) (inrange reserve)))
(define-fun charge () Int (div (+ (* unit 5) 99) 100))
(assert (and (<= 0 unit) (<= unit 1000000000)))
(assert (or (distinct charge (div (+ unit 19) 20))
            (distinct (and (inrange total) (<= total cap) (<= total reserve))
                      (and (>= ceiling spent) (>= (- ceiling spent) unit)))
            (distinct (> unit charge) (>= unit 2))
            (> (+ (* unit 5) 99) 18446744073709551615)
            (> (+ unit 19) 18446744073709551615)))
(check-sat)
(reset)
"#,
    );
    q.text.push_str(
        r#"(define-fun zero () (_ BitVec 64) (_ bv0 64))
(define-fun one () (_ BitVec 64) (_ bv1 64))
(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun three () (_ BitVec 64) (_ bv3 64))
(define-fun slots () (_ BitVec 64) (_ bv64 64))
(declare-const actual (_ BitVec 64))
(assert (and (bvule actual p13) (=> (bvult p13 slots) (= p15 actual))))
(assert (and (bvule p6 (_ bv127 64)) (bvule p12 one) (bvule p13 slots) (bvule p15 p13)))
(define-fun eligible () Bool
  (and (distinct p0 zero) (distinct p1 zero) (distinct p2 p3 p7 zero)
       (distinct p4 zero) (= p4 p5) (= p6 (_ bv31 64))
       (bvuge p8 two) (bvule p8 (_ bv1000000000 64))))
(define-fun limit () (_ BitVec 64) (ite (bvule p9 p11) p9 p11))
(define-fun limited () Bool
  (or (= p13 slots) (bvult limit p14) (bvult (bvsub limit p14) p8) (bvuge actual p10)))
(define-fun expected () (_ BitVec 64)
  (ite eligible (ite (= p12 one) one (ite limited two three)) zero))
(define-fun amount () (_ BitVec 64) (ite (= expected three) p8 zero))
(define-fun cost () (_ BitVec 64) (bvudiv (bvadd gross (_ bv19 64)) (_ bv20 64)))
(push)
(assert (or error (distinct decision expected) (distinct gross amount) (distinct fee cost)
            (distinct net (bvsub gross cost))
            (and (distinct decision three) (or (distinct fee zero) (distinct net zero)))))
(check-sat)
(pop)
(push)
(assert (and (= p13 zero) (= p14 zero) (= p12 zero) (= p8 (_ bv106 64))
             (= decision three) (= fee (_ bv6 64)) (= net (_ bv100 64))))
(check-sat)
(pop)
(push)
(assert (and (= p12 one) (= p13 slots) (= p11 zero) (= decision one) (= net zero)))
(check-sat)
(pop)
(push)
(assert (and (= p12 zero) (= p13 one) (= p14 #xffffffffffffffff)
             (= p11 p14) (= p9 p14) (= p10 one) (= p15 zero) (= decision two)))
(check-sat)
(pop)
"#,
    );
    q.text
}

#[test]
fn compiled_discovery_model_is_current() {
    let text = model();
    if text != include_str!("../../proof/ledger/discovery.smt2") {
        println!("{text}");
        panic!("stale discovery model")
    }
}

pub(super) fn lower(
    plan: &Plan,
    code: &[u8],
    key: &str,
    name: &str,
    n: usize,
    width: usize,
) -> String {
    assert_eq!(
        (plan.arity(), plan.effects(), plan.reads().len()),
        (n, 0, 0)
    );
    let mut text = format!(
        "#[rustfmt::skip]\nconst _: () = assert!(matches!(super::{key}, {code:?}));\n\n#[inline]\npub(super) fn {name}(row: &[u64; {n}]) -> Option<[u64; {width}]> {{\n"
    );
    for (i, &Op(op, a, b)) in plan.graph.code.iter().enumerate() {
        let expr = match op {
            1 => format!("{a}u64"),
            10 if a < n as u64 => format!("row[{a}]"),
            32..=46 if a < i as u64 && u64::from(b) < i as u64 => {
                format!("crate::calc({op}, v{a}, v{b})?")
            }
            _ => panic!("unsupported op {i}"),
        };
        writeln!(text, "    let v{i} = {expr};").unwrap();
    }
    let roots = plan
        .graph
        .roots
        .iter()
        .map(|&[effect, idx, aux]| {
            assert_eq!((effect, aux), (0, 0));
            format!("v{idx}")
        })
        .collect::<Vec<_>>();
    assert_eq!(roots.len(), width);
    writeln!(text, "    Some([{}])\n}}", roots.join(", ")).unwrap();
    text
}

#[test]
fn compiled_discovery_lowering_is_current() {
    use crate::award::PAIR;
    let mut text = lower(
        &compile(DISCOVERY).unwrap(),
        DISCOVERY,
        "DISCOVERY",
        "project",
        16,
        4,
    );
    text.push('\n');
    text.push_str(&lower(&compile(PAIR).unwrap(), PAIR, "PAIR", "pair", 19, 3));
    if text != include_str!("../award/project.rs") {
        println!("{text}");
        panic!("stale discovery lowering")
    }
}
