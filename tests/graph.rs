use serde_json::json;
use wtn_zyme::{Session, compile};

#[test]
fn all_nodes_reachable_and_topological() {
    let programs: &[&[u8]] = &[
        include_bytes!("../fixtures/gate.z"),
        include_bytes!("../fixtures/goal.z"),
        include_bytes!("../fixtures/capture.z"),
        &[2, 1, 97, 18, 64],
        &[2, 1, 98, 2, 1, 97, 18, 65],
        &[3, 2, 0, 128, 48, 50],
        &[18, 3, 2, 0, 130, 34, 52],
        &[18, 4, 32, 48, 18, 48],
    ];
    for &src in programs {
        let p = compile(src).unwrap();
        let g = p.graph();
        assert_eq!(p.artifact()[5], g);
        assert_eq!(g[1], p.effects());
        assert_eq!(
            Session::default().request(&json!([4, src])).unwrap(),
            json!([4, g])
        );
        let nodes = g[2].as_array().unwrap();
        let mut live = vec![false; nodes.len()];
        for r in g[3].as_array().unwrap() {
            live[r.as_u64().unwrap() as usize] = true
        }
        for (i, node) in nodes.iter().enumerate().rev() {
            assert!(live[i]);
            for v in node[5].as_array().unwrap() {
                let parent = v.as_u64().unwrap() as usize;
                assert!(parent < i);
                live[parent] = true;
            }
        }
    }
}
#[test]
fn effects_follow_live_dependencies() {
    assert_eq!(compile(&[18, 6, 129, 48]).unwrap().effects(), 0);
    assert_eq!(compile(&[2, 1, 97, 18, 64]).unwrap().effects(), 5);
    assert_eq!(
        compile(&[2, 1, 98, 2, 1, 97, 129, 65]).unwrap().effects(),
        8
    );
    let p = compile(&[3, 5, 0, 2, 1, 97, 129, 64, 50]).unwrap();
    assert_eq!(p.effects(), 64);
    assert_eq!(p.eval(&[]).unwrap()[0][1][5][1], 4);
}
#[test]
fn no_ignored_source_text() {
    for suffix in [b"# text".as_slice(), b"// x", b"/* */", b"\n", b" "] {
        assert!(compile(&[&[129, 48][..], suffix].concat()).is_err());
    }
}

#[test]
fn changes_reuse_only_unaffected_values() {
    let mut s = Session::default();
    let src = [18, 130, 34, 48, 18, 131, 32, 48, 18, 130, 34, 48];
    s.request(&json!([0, src])).unwrap();
    assert!(s.request(&json!([5, 1, 2])).is_err());
    s.request(&json!([1,1,[{"day":5}]])).unwrap();
    assert_eq!(
        s.request(&json!([5, 2, 2])).unwrap(),
        json!([5, 2, 4, [2, 3, 6, 8]])
    );
    assert_eq!(s.request(&json!([6, 2, 2, 4, 3])), Err((4, 4)));
    assert_eq!(s.request(&json!([6, 2, 2, u64::MAX, 4])), Err((7, 3)));
    assert_eq!(
        s.request(&json!([7, 2])).unwrap()[2],
        compile(&src).unwrap().graph()
    );
    assert_eq!(
        s.request(&json!([6, 2, 2, 4, 4])).unwrap(),
        json!([6, 3, 4, [[0, 20], [2, 20]]])
    );
    assert_eq!(s.request(&json!([6, 2, 2, 1, 4])), Err((14, 0)));
    assert_eq!(
        s.request(&json!([1,3,[{"day":6}]])).unwrap(),
        json!([1, 4, [[0, 24], [0, 9], [0, 24]]])
    );
}
#[test]
fn changed_literals_cannot_retarget_writes() {
    let mut s = Session::default();
    s.request(&json!([0, [2, 1, 97, 129, 64]])).unwrap();
    s.request(&json!([1, 1, []])).unwrap();
    assert_eq!(s.request(&json!([6, 2, 1, 255, 100])), Err((24, 2)));
}
#[test]
fn patch_matches_recompilation() {
    for day in 0..8 {
        let mut s = Session::default();
        s.request(&json!([0, [18, 129, 32, 4, 34, 48]])).unwrap();
        s.request(&json!([1,1,[{"day":day}]])).unwrap();
        for x in 0..=127 {
            let delta = s.request(&json!([6, x + 2, 2, x, 4])).unwrap();
            let full = compile(&[18, 128 + x, 32, 4, 34, 48])
                .unwrap()
                .eval(&[json!({"day":day})])
                .unwrap();
            assert_eq!(delta[3][0][1], full[0][1]);
        }
    }
}
