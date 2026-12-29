include!("matrix.rs");
include!("patch.rs");

#[test]
fn minimum_ranges_are_reusable_without_transferring_grants() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_minimize"]));
    let cost = all(&mut a, json!(["show", plan[1]["costs"]]));
    assert_eq!(cost[1]["probe"], json!([13, 104]));
    assert_eq!(
        cost[1]["pairs"],
        json!(["work", ["pairs", "phase_minimize", "holdout", 0]])
    );
    let tools = all(&mut a, json!(["show", plan[1]["pipeline"]]));
    let example = &plan[2]["example"];
    let outcome = a.request(example).unwrap();
    assert_eq!(outcome[1], 133);
    assert_eq!(outcome[4], json!([[0, 4, 2, 3], [7, 1, 0, 2]]));
    assert_eq!(outcome[5], false);
    let task = |a: &mut Agent, args: Value| {
        a.tool(&json!({"call":"task","args":args,"tokens":512,"remaining":4096}))
    };
    let run = task(
        &mut a,
        json!(["run", plan[2]["task"], [example[2], example[3]]]),
    );
    assert_eq!(run["data"], json!([outcome]));
    let read = &tools[1]["read"][1];
    let quote = &tools[1]["quote"][1];
    assert_eq!(tools[2]["query"], json!(["work", "phase_pipeline"]));
    let direct = all(&mut a, json!(["show", tools[2]["read"]]));
    assert_eq!(
        task(&mut a, json!(["show", read]))["data"][0][2][1][1],
        direct[1]["wire"][1]
    );
    let rev = json!("c1".repeat(32));
    let old = a.request(&json!([64, 130, rev, example[2], 4096])).unwrap();
    let orig = task(&mut a, json!(["run", read, [example[2], rev, 4096]]));
    assert_eq!(orig["data"], json!([outcome[2], old]));
    let parent = json!([orig["ref"], 1]);
    let key = json!({"2":parent});
    let pin = json!("92".repeat(32));
    let fresh = a.request(&json!([64, 130, pin, example[2], 8192])).unwrap();
    assert_ne!(old[4], fresh[4]);
    let next = task(
        &mut a,
        json!(["scoped", read, [key, pin, 8192], [[0, parent]]]),
    );
    assert_eq!(next["data"][1], fresh, "{next}");
    assert_eq!(next["data"][0][0], old[1]);
    for bad in [
        json!(["run", read, [key, pin, 8192]]),
        json!(["scoped", read, [key, pin, 8192], [[0, [orig["ref"], 0]]]]),
    ] {
        assert_eq!(task(&mut a, bad)["fault"], "reference");
    }
    let commit = all(&mut a, json!(["show", tools[2]["quote"]]));
    let mut q = commit[2]["example"].clone();
    q[6] = example[2].clone();
    let expected = a.request(&q).unwrap();
    let ticket = task(&mut a, json!(["run", quote, [old, q[2], q[3], q[4], q[5]]]));
    assert_eq!(ticket["data"][1], expected, "{ticket}");
    assert_eq!(expected[3], Value::Null);
    assert_eq!(expected[4], false);
    assert_eq!(tools[2]["authority"], json!([]));
    assert_eq!(tools[2]["retry"], false);
    assert_eq!(tools[2]["dispatch"], false);
}
