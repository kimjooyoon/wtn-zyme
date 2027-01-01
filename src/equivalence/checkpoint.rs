use super::*;
use crate::{
    checkpoint::{ADVANCE, OBSERVE},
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
    text
}

#[test]
fn checkpoint_artifacts_match_the_compiled_plans() {
    let rust = lowering();
    let proof = model();
    if rust != include_str!("../checkpoint/generated.rs")
        || proof != include_str!("../../proof/ledger/checkpoint.smt2")
    {
        print!("BEGIN_RUST\n{rust}BEGIN_SMT\n{proof}END_MODEL\n");
        panic!("checkpoint artifacts");
    }
}
