use super::checkpoint::{apply, query};
use crate::{
    compile,
    floor::{COMPARE, NEXT},
};

fn model() -> String {
    let mut q = query(COMPARE, 10);
    q.text.push_str(&super::folded::compare().1);
    q.text.push_str(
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
(assert (or fault (distinct output folded) (distinct expected output)))
(check-sat)
(pop)
(define-fun readMatch () Bool (= output (_ bv6 64)))
(define-fun create () Bool (= output (_ bv5 64)))
(define-fun change () Bool (= output (_ bv7 64)))
(declare-const stored (_ BitVec 64))
(declare-const target (_ BitVec 64))
(declare-const lost (_ BitVec 64))
(declare-const competitorHeight (_ BitVec 64))
(declare-const competitorRelease (_ BitVec 64))
(define-fun unknown () (_ BitVec 64) (_ bv65 64))
(define-fun bounded () Bool (and (bvule stored unknown) (bvugt target zero)
    (bvult target unknown) (bit lost)))
"#,
    );
    apply(
        &mut q,
        NEXT,
        4,
        |i| ["output", "stored", "target", "lost"][i].into(),
        "postFault",
        "post",
    );
    q.text.push_str(
        r#"(define-fun present () (_ BitVec 64) (ite (= post zero) zero one))
(define-fun exact () (_ BitVec 64) (ite (= post target) one zero))
(define-fun retained () (_ BitVec 64) (ite (= post stored) one zero))
(define-fun heldHeight () (_ BitVec 64) (ite (= exact one) p8 p6))
(define-fun heldRelease () (_ BitVec 64) (ite (= exact one) p9 p7))
(define-fun consistent () Bool (and (= p1 (ite (= stored zero) zero one))
    (= p2 (ite (= stored target) one zero))
    (=> (= stored target) (and (= p6 p8) (= p7 p9)))))
"#,
    );
    for (name, fault, inputs) in [
        (
            "stale",
            "staleFault",
            [
                "two",
                "present",
                "zero",
                "retained",
                "p4",
                "p5",
                "heldHeight",
                "heldRelease",
                "competitorHeight",
                "competitorRelease",
            ],
        ),
        (
            "repeat",
            "repeatFault",
            [
                "two",
                "present",
                "exact",
                "one",
                "one",
                "one",
                "heldHeight",
                "heldRelease",
                "p8",
                "p9",
            ],
        ),
        (
            "checkRead",
            "readFault",
            [
                "one",
                "present",
                "exact",
                "zero",
                "zero",
                "zero",
                "heldHeight",
                "heldRelease",
                "p8",
                "p9",
            ],
        ),
    ] {
        apply(
            &mut q,
            COMPARE,
            inputs.len(),
            |i| inputs[i].into(),
            fault,
            name,
        );
    }
    q.text.push_str(
        r#"(define-fun halt () Bool (or (= stored unknown) (= lost one)))
(define-fun wanted () (_ BitVec 64)
    (ite halt unknown (ite (or create change) target stored)))
(define-fun committed () Bool (and (not halt) (or create change)))
(push)
(assert (or (and (not valid) (distinct output zero))
    postFault staleFault repeatFault readFault
    (and bounded (or (distinct post wanted) (distinct (= post unknown) halt)
        (and consistent committed (or (distinct checkRead (_ bv6 64)) (distinct stale (_ bv4 64))
                                      (distinct repeat (_ bv4 64))))
        (and consistent (not halt) (not create)
            (or (bvult heldHeight p6) (bvult heldRelease p7)))))
    (and create (or (distinct p0 zero) (distinct p1 zero)))
    (and readMatch (or (distinct p0 one) (distinct p1 one) (distinct p2 one)))
    (and change (or (distinct p0 two) (distinct p1 one) (not linked)
                    (bvule p8 p6) (bvule p9 p7)
                    (distinct (bvsub p8 p6) one) (distinct (bvsub p9 p7) one)))))
(check-sat)
(pop)
(push)
(assert (and create (= p6 top) bounded (= lost one) (= stored zero) (= post unknown)))
(check-sat)
(pop)
(push)
(assert (and readMatch (not linked) (= p7 top) bounded (not halt) (= stored one) (= post one)))
(check-sat)
(pop)
(push)
(assert (and change (= p8 top) (= p9 top) bounded consistent (not halt)
    (= stored one) (= target two) (= post two) (= stale (_ bv4 64))
    (= checkRead (_ bv6 64)) (= repeat (_ bv4 64))))
(check-sat)
(pop)
"#,
    );
    q.text
}

#[test]
fn locked_floor_artifacts_are_generated_from_the_plan() {
    let mut rust = super::discovery::lower(
        &compile(COMPARE).unwrap(),
        COMPARE,
        "COMPARE",
        "compare",
        10,
        1,
    );
    rust.push('\n');
    rust.push_str(&super::discovery::lower(
        &compile(NEXT).unwrap(),
        NEXT,
        "NEXT",
        "next",
        4,
        1,
    ));
    let proof = model();
    if rust != include_str!("../floor/generated.rs")
        || proof != include_str!("../../proof/ledger/floor.smt2")
    {
        print!("BEGIN_RUST\n{rust}BEGIN_SMT\n{proof}END_MODEL\n");
        panic!("floor artifacts");
    }
}
