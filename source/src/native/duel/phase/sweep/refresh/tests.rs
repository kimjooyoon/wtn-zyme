use super::*;

fn records(choose_patch: bool) -> Result<[Value; 2]> {
    let mut data = vec![];
    for i in 0..2 {
        let mut prev = Vec::new();
        let mut direct = Vec::new();
        for j in 0..PAIRS {
            let time = if !choose_patch && i == 1 { 11000 } else { 5000 };
            prev.push([j, j % 2, 10000, 4800, time, 3000]);
            direct.push([j, j % 2, 1000, 2000]);
        }
        let id = identity(i)?;
        let block = json!([[id[0], id[1]], [3, 31, 64], prev]);
        data.push(json!([block, direct]));
    }
    split(json!([patch::header(), data, "e".repeat(64)]))
}

fn patch_pages(edits: &Value) -> Result<Vec<Value>> {
    let program = json!([
        program::header(),
        [[program::identity(0)?], [program::identity(1)?]]
    ]);
    patch::replay(edits, &edits[2], Some(&program))
}

#[test]
fn prior_costs_and_compiler_output_are_exactly_shared() -> Result<()> {
    for use_patch in [true, false] {
        let [old, raw] = records(use_patch)?;
        let pages = patch_pages(&old)?;
        let baseline = if use_patch {
            "phase_read_patch"
        } else {
            "phase_read_min"
        };
        let check = |v: &Value| replay(v, &old, &pages);
        let gate = check(&raw)?;
        assert_eq!(gate[11][2]["fallback"], baseline);
        assert_eq!(gate[11][2]["selected"], 139);
        assert_eq!(gate[11][2]["dispatch"], false);
        assert_eq!(gate[11][2]["memory_1000x"], false);
        assert_eq!(gate[11][2]["speed_1000x"], false);
        assert_eq!(gate[2][4], if use_patch { 4 } else { 2 });
        for ptr in [
            "/0/1",
            "/1/0/0/0",
            "/1/1/0/1",
            "/1/1/0/2",
            "/1/1/1/2",
            "/1/0/2/0/1",
            "/1/0/2/15/2",
            "/1/1/2/26/3",
            "/1/0/2/30/5",
            "/3",
            "/2",
        ] {
            let mut changed = raw.clone();
            *changed.pointer_mut(ptr).unwrap() = json!(44);
            assert_ne!(raw, changed);
            assert!(check(&changed).is_err(), "{ptr}")
        }
        let mut wrong = pages.clone();
        wrong[11][2]["selected"] = json!(139);
        assert!(replay(&raw, &old, &wrong).is_err());
    }
    Ok(())
}

#[test]
fn scoped_renewal_uses_both_trials_and_the_actual_prior_fallback() -> Result<()> {
    let mut a = wtn_zyme::Agent::open(None).map_err(|_| "refresh_agent")?;
    let first=a.tool(&json!({"call":"task","args":["run","phase_ingest",["ab".repeat(32),"phase_counts c1 c2\nphase_counts c3\n",500,128]],"remaining":4096,"tokens":512}));
    let pin = "cd".repeat(32);
    let path = json!([first["ref"], 0, 4]);
    let q = json!(["work", ["phase_rebind", path, pin, 8192], 1024]);
    let compiled = a
        .request(&json!([64, 130, pin, [[1, 2], [3, 1]], 8192]))
        .map_err(|_| "refresh_oracle")?;
    for use_patch in [false, true] {
        let [old, raw] = records(use_patch)?;
        let pages = patch_pages(&old)?;
        for (part, step) in [
            (None, "validated"),
            (Some(0usize), "train"),
            (Some(1), "holdout"),
        ] {
            let mut v = raw.clone();
            if let Some(i) = part {
                v[1][i][2][27][4] = json!(10031);
            }
            let epoch = "7d".repeat(32);
            let mut ledger = vec![json!(["source", [epoch, 38, 1]])];
            ledger.extend_from_slice(&pages);
            ledger.extend(replay(&v, &old, &pages)?);
            let mut g = crate::Graph {
                epoch: epoch.clone(),
                ..Default::default()
            };
            assert!(g.ask(&q).is_none());
            let gate = json!({"graph":epoch,"ledger":ledger,"verified":[]});
            let binding = crate::hash(&serde_json::to_vec(&gate)?);
            crate::gate::bind_review(&mut g, &gate, &binding)?;
            let page = g.ask(&q).ok_or("refresh_review")?;
            let rr = &page[3][1];
            assert_eq!(rr[2], step);
            let mut call = rr[3].clone();
            let name = if part.is_none() {
                "phase_refresh"
            } else if use_patch {
                "phase_read_patch"
            } else {
                "phase_read_min"
            };
            assert_eq!(call["args"][1], name);
            assert_eq!(call["args"][3], json!([[0, path]]));
            call["remaining"] = json!(8192);
            call["tokens"] = json!(512);
            let answer = a.tool(&call);
            assert_eq!(
                answer["data"][rr[4].as_u64().unwrap() as usize],
                compiled,
                "{answer}"
            );
            let next = json!([
                "work",
                ["phase_rebind", [answer["ref"], rr[4]], pin, 30],
                1024
            ]);
            assert!(g.ask(&next).is_some());
            for bad in [
                json!([0, 0]),
                json!([1, 32]),
                json!([1, 0, 3]),
                json!([1, 0, 4, 5]),
                json!([1]),
                json!([1, "0"]),
            ] {
                assert!(
                    g.ask(&json!(["work", ["phase_rebind", bad, pin, 8192], 1024]))
                        .is_none()
                );
            }
            g.ledger.as_mut().unwrap()[24][2]["fallback"] = json!("unknown");
            assert!(g.ask(&q).is_none());
        }
    }
    Ok(())
}
