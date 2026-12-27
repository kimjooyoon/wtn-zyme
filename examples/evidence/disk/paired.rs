use super::*;

pub(crate) fn collect(record: &Value) -> Value {
    let modes = [2, 3].map(|i| num(&record["route"][i][0]));
    assert!(matches!(modes, [70 | 72, 71 | 73]));
    let (events, queries) = inputs(false);
    let inputs = [text(&events), text(&queries)];
    let witness = &file("perf/protocol.json")["matched"]["witness"][1];
    assert_eq!(&record["matched"][1], witness);
    let mut pairs = Vec::with_capacity(31);
    for i in 0..31 {
        let first = i % 2;
        let mut samples = [[[0u64; 2]; 2]; 2];
        for (metric, rss) in [false, true].into_iter().enumerate() {
            let stage = Stage::new();
            let roots = [stage.dir("a"), stage.dir("b")];
            for k in 0..2 {
                let mut outputs = [vec![], vec![]];
                for side in [first, 1 - first] {
                    let root = &roots[side];
                    let mut cmd = if side == 0 {
                        wtn(root, ["add", "snapshot"][k])
                    } else {
                        bridge(root, modes[k], k == 0)
                    };
                    let (reply, cost) = observe(&mut cmd, &inputs[k], rss);
                    outputs[side] = reply;
                    samples[k][side][metric] = cost;
                }
                check_bytes(&outputs[0], &outputs[1]);
                for root in &roots {
                    check_bytes(&history(root), &inputs[0]);
                }
                assert_eq!(
                    digest(&[&inputs[k], &outputs[0]]),
                    json!([witness[2 * k], witness[2 * k + 1]])
                );
            }
        }
        pairs.push(json!([i, first, samples]));
    }
    json!({"v":1,"modes":modes,"witness":witness,"pairs":pairs})
}
