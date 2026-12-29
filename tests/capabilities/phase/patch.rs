#[test]
fn splice_read_quote_resume_share_one_ordered_selection() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_patch"]));
    let costs = all(&mut a, json!(["show", plan[1]["costs"]]));
    let bind = all(&mut a, json!(["show", plan[1]["rebind"]]));
    assert_eq!(costs[1]["probe"], json!([13, 105]));
    assert_eq!(
        costs[1]["pairs"],
        json!(["work", ["pairs", "phase_patch", "holdout", 0]])
    );
    assert_eq!(bind[1]["query"][1][0], "phase_rebind");
    assert_eq!(bind[2]["authority"], json!([]));
    assert_eq!(bind[2]["dispatch"], false);
    assert_eq!(bind[2]["retry"], false);
    let task = |a: &mut Agent, args: Value| {
        a.tool(&json!({"call":"task","args":args,"tokens":512,"remaining":4096}))
    };
    let ops = &plan[2];
    let q = &ops["example"];
    let want = json!([[0, 4], [7, 1], [6, 4]]);
    let recipe = a.request(q).unwrap();
    assert_eq!(recipe[1], 134);
    assert_eq!(recipe[2][0], 3);
    assert_eq!(recipe[5], false);
    assert_eq!(
        a.request(&json!([64, 134, want, [], 8192])).unwrap(),
        recipe
    );
    let save = task(&mut a, json!(["run", ops["task"], [q[2], q[3], q[4]]]));
    assert_eq!(save["data"], json!([recipe]));
    let host = all(&mut a, json!(["show", "commit_window_program"]));
    let mut raw = host[2]["example"].clone();
    raw[6] = want.clone();
    raw[7] = json!(0);
    let expected = a.request(&raw).unwrap();
    let read = a.request(&json!([64, 130, raw[2], want, 8192])).unwrap();
    let parent = json!([save["ref"], 0]);
    let key = json!({"2":parent});
    let scoped = json!([[0, parent]]);
    let bound = task(
        &mut a,
        json!(["scoped", ops["read"], [key, [], raw[2], 8192], scoped]),
    );
    assert_eq!(bound["data"], json!([read]), "{bound}");
    let quote = task(
        &mut a,
        json!([
            "scoped",
            ops["quote"],
            [key, [], raw[2], raw[3], raw[4], raw[5]],
            scoped
        ]),
    );
    assert_eq!(quote["data"], json!([expected]), "{quote}");
    assert!(expected[3].is_null());
    assert_eq!(expected[4], false);
    let prior = a
        .request(&json!([64, 130, "7c".repeat(32), q[2], 4096]))
        .unwrap();
    let both = task(
        &mut a,
        json!([
            "run",
            bind[2]["pair"][1],
            [prior, q[3], raw[2], 8192, raw[3], raw[4], raw[5]]
        ]),
    );
    assert_eq!(both["data"], json!([read, expected]), "{both}");
    assert_eq!(ops["pair"], bind[2]["pair"][1]);
    assert_ne!(prior[4], read[4]);
    for bad in [
        json!(["run", ops["read"], [key, [], raw[2], 8192]]),
        json!([
            "scoped",
            ops["read"],
            [key, [], raw[2], 8192],
            [[0, [save["ref"], 1]]]
        ]),
    ] {
        assert_eq!(task(&mut a, bad)["fault"], "reference");
    }
    let mut typed = raw.clone();
    typed[6] = recipe.clone();
    assert_eq!(a.request(&typed).unwrap(), expected);
    let seal: [u8; 32] = hex::decode(expected[1][3].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let n = expected[2][4].as_u64().unwrap() as usize;
    let frame = a.prepare_commit(&raw).unwrap().release(&seal, n).unwrap();
    assert_eq!(
        a.prepare_commit(&typed).unwrap().release(&seal, n).unwrap(),
        frame
    );
    let mut wrong = seal;
    wrong[0] ^= 1;
    assert!(
        a.prepare_commit(&typed)
            .unwrap()
            .release(&wrong, n)
            .is_err()
    );
    assert!(
        a.prepare_commit(&typed)
            .unwrap()
            .release(&seal, n - 1)
            .is_err()
    );
    let recovery = all(&mut a, json!(["show", "event_recovery"]));
    let digest = &recovery[2]["example"][3];
    let saved = a.request(&json!([64, 129, 0, digest, raw, 16384])).unwrap();
    assert_eq!(
        a.request(&json!([64, 129, 0, digest, typed, 16384]))
            .unwrap(),
        saved
    );
    assert_eq!(
        a.request(&json!([64, 120, saved[2], [131, recipe], 16384]))
            .unwrap(),
        saved[3]
    );
    let mut bad = recipe;
    bad[3] = json!("f1".repeat(32));
    typed[6] = bad.clone();
    assert!(a.request(&typed).is_err());
    assert!(a.prepare_commit(&typed).is_err());
    assert!(
        a.request(&json!([64, 129, 0, digest, typed, 16384]))
            .is_err()
    );
    assert!(
        a.request(&json!([64, 120, saved[2], [131, bad], 16384]))
            .is_err()
    );
}
