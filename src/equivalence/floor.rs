use crate::{compile, floor::COMPARE};

fn model() -> String {
    let mut t = super::checkpoint::circuit(COMPARE, 10);
    t.push_str(
        r#"(define-fun bit ((x (_ BitVec 64))) Bool (or (= x zero) (= x one)))
(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun valid () Bool (and (bvule p0 two) (bit p1) (bit p2) (bit p3) (bit p4) (bit p5)))
(define-fun successor () Bool
    (and (distinct p6 zero) (distinct p6 top) (distinct p7 top)
         (= p8 (bvadd p6 one)) (= p9 (bvadd p7 one))))
(define-fun linked () Bool (and (= p3 one) (= p4 one) (= p5 one)))
(define-fun expected () (_ BitVec 64)
    (ite (not valid) zero
    (ite (= p0 zero) (ite (= p1 zero) (_ bv5 64) two)
    (ite (= p1 zero) one
    (ite (= p0 one) (ite (= p2 one) (_ bv6 64) (_ bv3 64))
    (ite (and linked successor) (_ bv7 64) (_ bv4 64)))))))
(push)
(assert (or fault (distinct expected output)))
(check-sat)
(pop)
(define-fun readMatch () Bool (= output (_ bv6 64)))
(define-fun create () Bool (= output (_ bv5 64)))
(define-fun change () Bool (= output (_ bv7 64)))
(push)
(assert (or (and (not valid) (distinct output zero))
    (and create (or (distinct p0 zero) (distinct p1 zero)))
    (and readMatch (or (distinct p0 one) (distinct p1 one) (distinct p2 one)))
    (and change (or (distinct p0 two) (distinct p1 one) (not linked)
                    (bvule p8 p6) (bvule p9 p7)
                    (distinct (bvsub p8 p6) one) (distinct (bvsub p9 p7) one)))))
(check-sat)
(pop)
(push)
(assert (and create (= p6 top)))
(check-sat)
(pop)
(push)
(assert (and readMatch (not linked) (= p7 top)))
(check-sat)
(pop)
(push)
(assert (and change (= p8 top) (= p9 top)))
(check-sat)
(pop)
"#,
    );
    t
}

#[test]
fn locked_floor_artifacts_are_generated_from_the_plan() {
    let rust = super::discovery::lower(
        &compile(COMPARE).unwrap(),
        COMPARE,
        "COMPARE",
        "compare",
        10,
        1,
    );
    let proof = model();
    if rust != include_str!("../floor/generated.rs")
        || proof != include_str!("../../proof/ledger/floor.smt2")
    {
        print!("BEGIN_RUST\n{rust}BEGIN_SMT\n{proof}END_MODEL\n");
        panic!("floor artifacts");
    }
}
