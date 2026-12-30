use super::*;
use crate::kernel::projector::{Word, project};
use crate::{award::PROGRAM, compile};

#[derive(Clone)]
struct Expr(String);
struct Predicate(String);

impl std::ops::BitAnd for Predicate {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(format!("(and {} {})", self.0, rhs.0))
    }
}

impl std::ops::BitOr for Predicate {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(format!("(or {} {})", self.0, rhs.0))
    }
}

impl Word for Expr {
    type Flag = Predicate;
    fn same(self, other: Self) -> Predicate {
        Predicate(format!("(= {} {})", self.0, other.0))
    }
    fn live(self) -> Predicate {
        Predicate(format!("(distinct {} zero)", self.0))
    }
    fn zero() -> Self {
        Self("zero".into())
    }
    fn odd(self) -> Predicate {
        Predicate(format!("(= (bvand {} one) one)", self.0))
    }
    fn update(self, r: Self) -> Predicate {
        Predicate(format!("(= {} (bvsub two (bvand {} one)))", self.0, r.0))
    }
    fn advance(self, active: Predicate) -> Self {
        Self(format!(
            "(ite {} (ite (= {} maxrev) zero (bvadd {} one)) {})",
            active.0, self.0, self.0, self.0
        ))
    }
    fn select(self, active: Predicate) -> Self {
        Self(format!("(ite {} {} zero)", active.0, self.0))
    }
}

fn model() -> String {
    let plan = compile(PROGRAM).unwrap();
    assert!(plan.projector().unwrap().fused());
    assert_eq!(
        (plan.arity(), plan.effects(), plan.reads().len()),
        (7, 0, 0)
    );
    let [[0, root, 0]] = plan.graph.roots.as_slice() else {
        panic!()
    };
    let mut q = Query::new(plan.arity());
    let nodes = q.source(&plan, false);
    let faults = nodes
        .iter()
        .map(|n| n.fail.as_str())
        .filter(|f| *f != "false")
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(q.text, "(define-fun error () Bool (or {faults}))").unwrap();
    writeln!(q.text, "(define-fun next () {BV} {})", nodes[*root].expr).unwrap();
    q.text.push_str(
        r#"(define-fun zero () (_ BitVec 64) (_ bv0 64))
(define-fun one () (_ BitVec 64) (_ bv1 64))
(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun maxrev () (_ BitVec 64) #xffffffffffffffff)
(define-fun bound () Bool (and (bvugt p1 zero) (bvugt p2 zero) (= p1 p4) (= p2 p5)))
(define-fun pending () Bool (= ((_ extract 0 0) p3) #b0))
(define-fun live () Bool (and bound (= p3 p6) (distinct p3 zero)))
(define-fun reading () Bool (and (= p0 zero) (not pending)))
(define-fun writing () Bool
  (and (distinct p3 maxrev)
       (ite pending (= p0 two) (= p0 one))))
(define-fun reference () (_ BitVec 64)
  (ite live (ite reading p3 (ite writing (bvadd p3 one) zero)) zero))
"#,
    );
    let row: [Expr; 7] = std::array::from_fn(|i| Expr(format!("p{i}")));
    let lowered = project(row.clone());
    let mut read = row;
    read[0] = Expr::zero();
    writeln!(q.text, "(define-fun fused () {BV} {})", lowered.0).unwrap();
    writeln!(
        q.text,
        "(define-fun read_group () {BV} {})",
        project(read).0
    )
    .unwrap();
    q.text.push_str(r#"
(push)
(assert (or error (distinct next reference) (distinct next fused)
            (and (distinct p3 p6) (distinct next zero))
            (and (= p0 zero) (distinct next read_group))))
(check-sat)
(pop)
(push)
(assert (distinct next zero))
(assert (or (not bound) (distinct p6 p3)
            (and (= p0 zero) (or pending (distinct next p3)))
            (and (distinct p0 zero) (or (bvule next p3) (= ((_ extract 0 0) next) ((_ extract 0 0) p3))))))
(check-sat)
(pop)
(push)
(assert (and (= p0 zero) (= p3 maxrev) (= next maxrev)))
(check-sat)
(pop)
(push)
(assert (and (= p0 one) (= p3 one) (= next two)))
(check-sat)
(pop)
(push)
(assert (and (= p0 two) (= next maxrev)))
(check-sat)
(pop)
"#);
    q.text
}

#[test]
fn compiled_award_model_is_current() {
    let text = model();
    if text != include_str!("../../proof/ledger/award.smt2") {
        println!("{text}");
        panic!("stale review model")
    }
}
