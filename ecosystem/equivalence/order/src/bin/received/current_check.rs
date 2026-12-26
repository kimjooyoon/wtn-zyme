use super::*;
use std::fmt::Write as _;

const POLICY: &[u8] = include_bytes!("../../../received.sequence.json");
const CONFIG25: &[u8] = include_bytes!("../../../received.sequence.cases.json");

fn difference(reference: &[u8], candidate: &[u8]) -> Value {
    if reference == candidate {
        return Value::Null;
    }
    let at = reference
        .iter()
        .zip(candidate)
        .take_while(|(a, b)| a == b)
        .count();
    json!([at, reference.get(at), candidate.get(at)])
}

pub(crate) fn verify(market: &Market<'_>) -> Value {
    let cfg: Value = serde_json::from_slice(CONFIG25).unwrap();
    let sample = &cfg["bench"][0];
    let [orders, steps, action]: [usize; 3] = serde_json::from_value(sample.clone()).unwrap();
    assert_eq!(action, 1);
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let mut approval = Approval::default();
    let kit = cases.purchase(market, Some(&mut approval));
    assert_eq!(kit.ids.len(), orders);
    let wt = &market.pinned.as_ref().unwrap().0;
    let buyer = market.lab.actor(cases.roles[1]);
    let complete = Root::new(&kit.fill(market, &cases, "full", orders));
    for &k in &cases.judged {
        complete.add(wt, &format!("accept {} {buyer}", kit.ids[k]));
    }
    let seed = complete.read();
    let revision = deals::hash(&seed[1]);
    let mut plan = Vec::with_capacity(steps * (orders + 2));
    for _ in 0..steps {
        let first = 1 + plan.len() as u64;
        plan.extend(metadata(&approval.args, first, &revision, &kit, orders));
    }
    let calls = plan.len();
    let input = rpc(plan);
    let anchor = approval.anchor.as_ref().unwrap();
    let versions = pins(&seed);
    let open = anchor.frame(versions, 1, 2, &[]).unwrap();
    let wire = anchor
        .sequence(
            versions,
            1,
            2,
            &[],
            [(steps - 1).try_into().unwrap(), action.try_into().unwrap()],
        )
        .unwrap();
    assert_eq!(&open[44..110], &wire[44..110]);
    assert_eq!(&open[110..], &wire[112..]);
    let mut hex = String::with_capacity(open.len() * 2);
    for byte in open {
        write!(hex, "{byte:02x}").unwrap();
    }
    let oracle = Root::new(&seed);
    let target = Root::new(&seed);
    let raw = limited(market, &oracle, 0, buyer, &input);
    let expected = body(&raw);
    let actor = cases.roles[1].to_string();
    let actual = held(&target, &market.lab.program, &["3", &actor, "3"], &wire);
    for root in [&oracle, &target] {
        assert_eq!(root.read(), seed);
        writer(root);
    }
    let delta = difference(expected, &actual);
    if delta.is_null() {
        let mut replies = lines(expected).into_iter();
        for i in 0..steps {
            let page = replies.next().unwrap();
            assert_eq!(page["id"], 1 + i * (orders + 2));
            let receipt = checked(page);
            assert_eq!(receipt["revision"], revision);
            assert_eq!(receipt["purchase"]["payment"], "paid");
            assert_eq!(receipt["purchase"]["retry_payment"], false);
            for &k in &kit.order {
                assert_eq!(checked(replies.next().unwrap())["value"], kit.samples[k]);
            }
            assert_eq!(checked(replies.next().unwrap()), json!({"unchanged":true}));
        }
        assert!(replies.next().is_none());
    }
    json!({"v":cfg["v"],"sample":sample,"approval":approval.args["purchase"]["v"],
        "policy":deals::hash(POLICY),"open":hex,"pair":identity(&input,&wire,expected,&seed),
        "raw":deals::hash(&raw),"size":[calls,1,input.len()-header().len(),wire.len(),expected.len()],
        "reply":deals::hash(&actual),"needs":deals::hash(&seed[0]),"delta":delta,"external_evidence":0})
}

#[cfg(test)]
#[test]
fn exact_offset() {
    assert_eq!(difference(b"\0a\n", b"\0a\n"), Value::Null);
    assert_eq!(difference(b"\0a\n", b"\0b\n"), json!([1, 97, 98]));
    assert_eq!(difference(b"a\n", b"a"), json!([1, 10, null]));
    assert_eq!(difference(b"", b"\0"), json!([0, null, 0]));
}
