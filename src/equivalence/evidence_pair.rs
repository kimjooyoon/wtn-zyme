use super::*;
use crate::{award::PAIR, compile};

fn model() -> String {
    let plan = compile(PAIR).unwrap();
    assert_eq!(
        (plan.arity(), plan.effects(), plan.reads().len()),
        (19, 0, 0)
    );
    let mut q = Query::new(19);
    let nodes = q.source(&plan, false);
    let faults = nodes
        .iter()
        .map(|n| n.fail.as_str())
        .filter(|s| *s != "false")
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(q.text, "(define-fun error () Bool (or {faults}))").unwrap();
    assert_eq!(plan.graph.roots.len(), 3);
    for (&[effect, idx, aux], name) in plan.graph.roots.iter().zip(["scope", "origin", "roles"]) {
        assert_eq!((effect, aux), (0, 0));
        writeln!(q.text, "(define-fun {name} () {BV} {})", nodes[idx].expr).unwrap();
    }
    q.text.push_str(
        r#"(define-fun zero () (_ BitVec 64) (_ bv0 64))
(define-fun one () (_ BitVec 64) (_ bv1 64))
(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun three () (_ BitVec 64) (_ bv3 64))
(define-fun complete () Bool (not (or
  (= p5 zero) (= p6 zero) (= p7 zero) (= p8 zero) (= p9 zero) (= p10 zero)
  (= p13 zero) (= p14 zero) (= p15 zero) (= p16 zero) (= p17 zero) (= p18 zero))))
(define-fun matched () Bool (and (= p5 p13) (= p6 p14) (= p7 p15) (= p8 p16) (= p9 p17)))
(define-fun known () Bool (and (distinct p3 zero) (distinct p11 zero)))
(define-fun overlap ((a (_ BitVec 64))) Bool
  (and (distinct a zero) (or (= a p0) (= a p1) (= a p2))))
(define-fun linked () Bool
  (or (overlap p4) (overlap p12) (and (= p4 p12) (distinct p4 zero))))
(define-fun absent () Bool
  (or (= p0 zero) (= p1 zero) (= p2 zero) (= p4 zero) (= p12 zero)))
(push)
(assert (or error
  (distinct scope (ite complete (ite matched (ite (= p10 p18) three two) one) zero))
  (distinct origin (ite known (ite (= p3 p11) one two) zero))
  (distinct roles (ite linked one (ite absent zero two)))))
(check-sat)
(pop)
(push)
(assert (or
  (and (= scope two) (or (not matched) (not complete) (= p10 p18)))
  (and (= origin two) (or (not known) (= p3 p11)))
  (and (= roles two) (or linked absent))
  (and linked (distinct roles one))))
(check-sat)
(pop)
(push)
(assert (and (= scope three) (= origin one) (= roles one) (= p2 p4) (distinct p4 zero)))
(check-sat)
(pop)
(push)
(assert (and complete (distinct p8 p16) (distinct p10 p18) (= scope one) (= roles two)))
(check-sat)
(pop)
(push)
(assert (and (= scope two) (= origin zero) (= p0 zero) (= p2 p12) (= roles one)))
(check-sat)
(pop)
"#,
    );
    q.text
}

#[test]
fn compiled_evidence_pair_model_is_current() {
    let text = model();
    if text != include_str!("../../proof/ledger/evidence_pair.smt2") {
        println!("{text}");
        panic!("stale pair model")
    }
}
