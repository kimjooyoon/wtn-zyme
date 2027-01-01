use super::*;
use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};

fn proof(t: &Value, seed: u8, start: u64, end: u64) -> (Vec<u8>, String, String) {
    let signer = PqdsaKeyPair::from_seed(&ML_DSA_87_SIGNING, &[seed; 32]).unwrap();
    let mut proof = vec![0; SIZE];
    let key = signer.public_key().as_ref();
    proof[..8].copy_from_slice(&start.to_be_bytes());
    proof[8..16].copy_from_slice(&end.to_be_bytes());
    proof[16..16 + KEY].copy_from_slice(key);
    let pin = hash(key);
    let msg = message(t, &pin, start, end).unwrap();
    assert_eq!(signer.sign(&msg, &mut proof[16 + KEY..]).unwrap(), SIG);
    (proof, pin, hash(&msg))
}

fn target() -> Value {
    let g = Graph {
        epoch: hash(b"graph"),
        ..Graph::default()
    };
    binding(&g, None, &hash(b"executable")).unwrap()
}

#[test]
fn approved_release_is_bound_to_the_loaded_graph_executable_and_each_attachment() {
    let t = target();
    let (raw, signer, pin) = proof(&t, 11, 40, 140);
    let accepted = |v: &Value| check(v, &signer, &pin, &raw, 52, Instant::now()).is_ok();
    assert!(accepted(&t));
    for i in 0..8 {
        let mut other = t.clone();
        other[i] = json!(hash(b"unapproved"));
        assert!(!accepted(&other), "{i}");
    }
    let (new, rotated, latest) = proof(&t, 12, 40, 140);
    assert!(check(&t, &rotated, &latest, &new, 52, Instant::now()).is_ok());
    for (k, h, s) in [
        (&rotated, &latest, &raw),
        (&signer, &pin, &new),
        (&signer, &latest, &new),
        (&rotated, &pin, &raw),
    ] {
        assert!(check(&t, k, h, s, 52, Instant::now()).is_err());
    }
    let (new, _, latest) = proof(&t, 11, 50, 150);
    assert!(check(&t, &signer, &latest, &raw, 52, Instant::now()).is_err());
    assert!(check(&t, &signer, &pin, &new, 52, Instant::now()).is_err());
}

#[test]
fn old_suites_malformed_frames_and_wrong_time_never_start_mcp() {
    let t = target();
    let (raw, k, h) = proof(&t, 13, 20, 60);
    let verify = |b: &[u8], at| check(&t, &k, &h, b, at, Instant::now());
    for time in [0, 19, 60, 61, u64::MAX] {
        assert!(verify(&raw, time).is_err());
    }
    for n in [0, 16, 16 + 32 + 64, 16 + 1952 + 3309, SIZE - 1] {
        assert!(verify(&raw[..n], 35).is_err());
    }
    let mut long = raw.clone();
    long.push(0);
    assert!(verify(&long, 35).is_err());
    for i in [0, 7, 8, 15, 16, 16 + KEY - 1, 16 + KEY, SIZE - 1] {
        let mut wrong = raw.clone();
        wrong[i] ^= 1;
        assert!(verify(&wrong, 35).is_err());
    }
    for (s, e) in [(0, 1), (1, 1), (3, 2), (1, HOUR + 2), (1, u64::MAX)] {
        assert!(message(&t, &k, s, e).is_err());
    }
    let lease = verify(&raw, 20).unwrap();
    assert!(lease.valid(59, 39));
    assert!(!lease.valid(20, 40));
    assert!(!lease.valid(19, 0));
    assert!(!lease.valid(60, 0));
    assert!(image().is_ok());
}

#[test]
fn runtime_changes_in_attached_evidence_change_the_release_statement() {
    let mut g = Graph {
        epoch: hash(b"graph"),
        ..Graph::default()
    };
    let identity = |g: &Graph| binding(g, None, &hash(b"executable")).unwrap();
    let before = identity(&g);
    g.report = Some(json!({"id":2}));
    let after = identity(&g);
    assert_ne!(before, after);
    g.trials.insert("claim".into(), json!([1, 2]));
    assert_ne!(identity(&g), after);
    assert!(binding(&Graph::default(), None, &hash(b"executable")).is_err());
}
