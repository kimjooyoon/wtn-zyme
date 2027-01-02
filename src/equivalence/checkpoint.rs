use super::*;
use crate::{
    checkpoint::{ADVANCE, APPOINT, IMAGES, OBSERVE, OPENING, QUORUM},
    compile,
};

pub(super) fn apply(
    q: &mut Query,
    code: &[u8],
    arity: usize,
    input: impl Fn(usize) -> String,
    fault: &str,
    output: &str,
) {
    let plan = compile(code).unwrap();
    assert_eq!(
        (plan.arity(), plan.effects(), plan.reads().len()),
        (arity, 0, 0)
    );
    let [[0, root, 0]] = plan.graph.roots.as_slice() else {
        panic!()
    };
    let terms = q.source_with(&plan, false, input);
    let errors = terms
        .iter()
        .filter(|t| t.fail != "false")
        .map(|t| t.fail.as_str())
        .collect::<Vec<_>>();
    let faults = if errors.is_empty() {
        "false".into()
    } else {
        format!("(or {})", errors.join(" "))
    };
    writeln!(q.text, "(define-fun {fault} () Bool {faults})").unwrap();
    writeln!(
        q.text,
        "(define-fun {output} () {BV} {})",
        terms[*root].expr
    )
    .unwrap();
}

pub(super) fn query(code: &[u8], arity: usize) -> Query {
    let mut q = Query::new(arity);
    apply(&mut q, code, arity, |i| format!("p{i}"), "fault", "output");
    writeln!(q.text, "(define-fun zero () {BV} {ZERO})").unwrap();
    writeln!(q.text, "(define-fun one () {BV} {ONE})").unwrap();
    writeln!(q.text, "(define-fun top () {BV} {MAX})").unwrap();
    q
}

pub(super) fn circuit(code: &[u8], arity: usize) -> String {
    query(code, arity).text
}

fn model() -> String {
    let mut t = circuit(ADVANCE, 4);
    t.push_str(&super::folded::advance().1);
    t.push_str(
        r#"(define-fun next () Bool
    (and (distinct p0 zero) (distinct p0 top) (distinct p1 top)
         (= (bvadd p0 one) p2) (= (bvadd p1 one) p3)))
(assert (or fault (distinct output folded) (distinct output (ite next one zero))))
(check-sat)
(reset)
"#,
    );
    t.push_str(&circuit(OBSERVE, 5));
    t.push_str(&super::folded::observe().1);
    t.push_str(
        r#"(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun deadline () (_ BitVec 64) (bvadd p0 (_ bv300 64)))
(define-fun overflow () Bool (bvult deadline p0))
(define-fun ok () Bool
    (and (bvule p0 p1) (bvule p1 p3) (bvult p3 p2)
         (bvule p2 deadline) (bvult p4 (bvsub p2 p0))))
(define-fun status () (_ BitVec 64) (ite overflow two (ite ok one zero)))
(push)
(assert (or fault (distinct output folded) (distinct output status)
            (and (= output one) (or (bvuge p4 (_ bv300 64)) (bvuge p3 p2)))))
(check-sat)
(pop)
(push)
(assert (and (= output one) (= p2 top) (= p4 (_ bv299 64))))
(check-sat)
(pop)
(push)
(assert (and (= output zero) (= p3 p2) (= p4 zero)))
(check-sat)
(pop)
(push)
(assert (and (= output two) (= p0 top)))
(check-sat)
(pop)
"#,
    );
    t
}

fn quorum_model() -> String {
    let mut t = circuit(QUORUM, 6);
    t.push_str(
        r#"(define-fun three () (_ BitVec 64) (_ bv3 64))
(define-fun latest () Bool (= p0 (_ bv6 64)))
(define-fun consensus () Bool (or (= p0 zero) (= p0 one) (= p0 three)))
(define-fun enough () Bool
    (bvugt (bvmul ((_ zero_extend 2) p1) (_ bv3 66))
           (bvmul ((_ zero_extend 2) p2) (_ bv2 66))))
(define-fun valid () Bool
    (and (bvule p0 (_ bv6 64)) (bvule p2 (_ bv64 64))
         (distinct p1 zero) (bvule p1 p3) (bvule p3 p2) (= p3 p5)
         (=> consensus (and (= p1 three) (= p2 three)))
         (ite latest (and (= p4 zero) (bvuge p2 three) enough) (= p4 p2))))
(push)
(assert (or fault (distinct output (ite valid one zero))))
(check-sat)
(pop)
(push)
(assert (= output one))
(assert (or (and latest (not enough)) (and consensus (distinct p3 three))
            (distinct p3 p5) (and (not latest) (distinct p2 p4))))
(check-sat)
(pop)
(push)
(assert (and latest (= p2 (_ bv64 64)) (= p3 (_ bv43 64)) (= output one)))
(check-sat)
(pop)
(push)
(assert (and latest (= p1 (_ bv2 64)) (= p2 three) (= p3 three) (= p4 zero)
             (= p5 three) (= output zero)))
(check-sat)
(pop)
(assert (and (= p0 (_ bv4 64)) (= p2 (_ bv64 64)) (= p3 one) (= output one)))
(check-sat)
"#,
    );
    t
}

fn appointment_model() -> String {
    let mut t = circuit(APPOINT, 5);
    t.push_str(
        r#"(define-fun three () (_ BitVec 64) (_ bv3 64))
(define-fun consensus () Bool (or (= p0 (_ bv4 64)) (= p0 (_ bv5 64)) (= p0 (_ bv9 64))))
(define-fun recovery () Bool (= p0 (_ bv10 64)))
(define-fun enough () Bool
    (bvugt (bvmul ((_ zero_extend 2) p1) (_ bv3 66))
           (bvmul ((_ zero_extend 2) p2) (_ bv2 66))))
(define-fun valid () Bool
    (and (bvule one p0) (bvule p0 (_ bv14 64))
         (bvule one p1) (bvule p1 p3) (bvule p3 p2) (bvule p2 (_ bv64 64))
         (= p3 p4) (=> (bvugt p0 three) (= p2 p3))
         (=> consensus (and (= p1 three) (= p2 three)))
         (=> recovery (and (bvuge p2 three) enough))))
(push)
(assert (or fault (distinct output (ite valid one zero))))
(check-sat)
(pop)
(push)
(assert (= output one))
(assert (or (= p0 zero) (bvuge p0 (_ bv15 64)) (distinct p3 p4)
            (and recovery (not enough)) (and (bvuge p0 (_ bv4 64)) (bvult p3 p2))))
(check-sat)
(pop)
(push)
(assert (and recovery (= p2 (_ bv64 64)) (= p1 (_ bv43 64)) (= output one)))
(check-sat)
(pop)
(push)
(assert (and recovery (= p1 (_ bv2 64)) (= p2 three) (= p3 three) (= p4 three) (= output zero)))
(check-sat)
(pop)
(assert (and (= p0 one) (= p2 (_ bv64 64)) (= p3 one) (= output one)))
(check-sat)
"#,
    );
    t
}

fn opening_model() -> String {
    let mut t = circuit(OPENING, 10);
    t.push_str(
        r#"(define-fun total () (_ BitVec 64) (_ bv10000000000000 64))
(define-fun half () (_ BitVec 64) (_ bv5000000000000 64))
(define-fun exact () Bool
  (and (= p0 one) (= p1 (_ bv3 64)) (= p2 total) (= p3 half) (= p4 half)
       (= p5 zero) (= p6 zero) (= p7 zero) (= p8 zero) (= p9 zero)))
(define-fun conserved () Bool
  (= ((_ zero_extend 1) p2) (bvadd ((_ zero_extend 1) p3) ((_ zero_extend 1) p4))))
(push)
(assert (or fault (distinct output (ite exact one zero))))
(check-sat)
(pop)
(push)
(assert (and (= output one) (or (not conserved) (distinct p8 zero) (distinct p9 zero))))
(check-sat)
(pop)
(push)
(assert (= output one))
(check-sat)
(pop)
(push)
(assert (and (= p2 total) (= p3 p4) (= (bvadd p3 p4) p2) (not conserved) (= output zero)))
(check-sat)
(pop)
(assert (and (= p3 half) (= p4 half) (= p2 total) (= p0 one) (= p1 (_ bv3 64))
             (= p5 zero) (= p6 zero) (= p7 zero) (= p8 one) (= p9 zero) (= output zero)))
(check-sat)
"#,
    );
    t
}

fn image_model() -> String {
    let mut t = circuit(IMAGES, 9);
    for (name, slots, cond) in [
        ("unknown", 9, "(bvugt p@ one)"),
        ("any", 9, "(= p@ one)"),
        ("base", 4, "(= p@ one)"),
    ] {
        write!(t, "(define-fun {name} () Bool (or").unwrap();
        for i in 0..slots {
            write!(t, " {}", cond.replace('@', &i.to_string())).unwrap();
        }
        t.push_str("))\n");
    }
    t.push_str(
        r#"(define-fun two () (_ BitVec 64) (_ bv2 64))
(define-fun three () (_ BitVec 64) (_ bv3 64))
(define-fun expected () (_ BitVec 64) (ite unknown zero (ite base three (ite any two one))))
(push)
(assert (or fault (distinct output expected)))
(check-sat)
(pop)
(push)
(assert (or (and (= output one) (or any unknown))
            (and (= output two) base)
            (and (distinct output zero) unknown)))
(check-sat)
(pop)
(push)
(assert (and (= p3 one) (= output three)))
(check-sat)
(pop)
(push)
(assert (and (= p4 one) (= output two)))
(check-sat)
(pop)
(assert (and (= p0 one) (= p8 top) (= output zero)))
(check-sat)
"#,
    );
    t
}

fn lowering() -> String {
    let emit = super::discovery::lower;
    let mut text = emit(
        &compile(ADVANCE).unwrap(),
        ADVANCE,
        "ADVANCE",
        "advance",
        4,
        1,
    );
    text.push('\n');
    text.push_str(&emit(
        &compile(OBSERVE).unwrap(),
        OBSERVE,
        "OBSERVE",
        "observe",
        5,
        1,
    ));
    text.push('\n');
    text.push_str(&emit(
        &compile(QUORUM).unwrap(),
        QUORUM,
        "QUORUM",
        "quorum",
        6,
        1,
    ));
    text.push('\n');
    text.push_str(&emit(
        &compile(APPOINT).unwrap(),
        APPOINT,
        "APPOINT",
        "appoint",
        5,
        1,
    ));
    text.push('\n');
    text.push_str(&emit(
        &compile(OPENING).unwrap(),
        OPENING,
        "OPENING",
        "opening",
        10,
        1,
    ));
    text.push('\n');
    text.push_str(&emit(
        &compile(IMAGES).unwrap(),
        IMAGES,
        "IMAGES",
        "images",
        9,
        1,
    ));
    text
}

#[test]
fn checkpoint_artifacts_match_the_compiled_plans() {
    let rust = lowering();
    let proof = model();
    let quorum = quorum_model();
    let appointments = appointment_model();
    let opening = opening_model();
    let images = image_model();
    if images != include_str!("../../proof/ledger/cutover_images.smt2")
        || quorum != include_str!("../../proof/ledger/custody_quorum.smt2")
        || appointments != include_str!("../../proof/ledger/custody_appointments.smt2")
        || opening != include_str!("../../proof/ledger/custody_opening.smt2")
        || rust != include_str!("../checkpoint/generated.rs")
        || proof != include_str!("../../proof/ledger/checkpoint.smt2")
    {
        print!(
            "BEGIN_RUST\n{rust}BEGIN_SMT\n{proof}BEGIN_QUORUM\n{quorum}BEGIN_APPOINTMENTS\n{appointments}BEGIN_OPENING\n{opening}BEGIN_IMAGES\n{images}END_MODEL\n"
        );
        panic!("checkpoint artifacts");
    }
}
