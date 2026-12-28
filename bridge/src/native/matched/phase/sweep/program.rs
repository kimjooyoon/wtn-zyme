use super::*;
use crate::native::matched::check::Scratch;
use serde_json::json;
use sha2::{Digest, Sha256};

#[test]
fn program_matches_native_and_refuses_other_grants_even_for_equal_outputs() {
    for body in [
        "deposit a0 100\noffer c5 a0 20\noffer c11 a0 20\ncancel c11 a0\n",
        "deposit a0 100\ndeposit a1 80\noffer c5 a0 20\nclaim c5 a1\nday\n",
    ] {
        let scratch = Scratch::new();
        let path = scratch.0.join("market.deals");
        fs::write(&path, body).unwrap();
        let mut agent = wtn_zyme::Agent::open(None).unwrap();
        for ranges in [
            json!([[4, 8, 0, 127]]),
            json!([[5, 3], [11, 1, -1, 7], [4, 8, 0, 4]]),
        ] {
            let build = |op: u8, cap: usize, agent: &mut wtn_zyme::Agent| {
                let q = json!([64, op, hex::encode(Sha256::digest(body)), ranges, cap]);
                let result = agent.request(&q).unwrap();
                assert_eq!(result[1], op);
                let args = vec![
                    result[4].as_str().unwrap().to_owned(),
                    "4".into(),
                    "11".into(),
                    result[2][2][2].to_string(),
                    cap.to_string(),
                ];
                (hex::decode(result[5].as_str().unwrap()).unwrap(), args)
            };
            let run = |code: &str, bytes: &[u8], args: &[String]| {
                let mut output = vec![];
                let res = Host::phase_sweep(code, &scratch.0, args, bytes, &mut output);
                assert!(res.is_ok() || output.is_empty());
                assert_eq!(fs::read(&path).unwrap(), body.as_bytes());
                res.map(|_| output)
            };
            let (raw, legacy) = build(127u8, 65536usize, &mut agent);
            let (compact, auth) = build(130, 65536, &mut agent);
            assert!(compact.len() < raw.len());
            let correct = run("127", &raw, &legacy).unwrap();
            assert_eq!(run("130", &compact, &auth).unwrap(), correct);
            assert_eq!(run("130", &compact, &legacy).unwrap_err().0, 31);
            assert_eq!(run("127", &raw, &auth).unwrap_err().0, 31);
            for (i, bad) in [(1, "5"), (2, "10"), (3, "1"), (4, "65535")] {
                let mut grant = auth.clone();
                grant[i] = bad.into();
                assert_eq!(run("130", &compact, &grant).unwrap_err().0, 18);
            }
            let (too_small, tiny) = build(130, correct.len() - 1, &mut agent);
            assert_eq!(run("130", &too_small, &tiny).unwrap_err().0, 4);
            let (exact, grant) = build(130, correct.len(), &mut agent);
            assert_eq!(run("130", &exact, &grant).unwrap(), correct);
            fs::write(&path, format!("{body}day\n")).unwrap();
            let mut out = vec![];
            assert_eq!(
                Host::phase_sweep("130", &scratch.0, &auth, &compact[..], &mut out)
                    .unwrap_err()
                    .0,
                19
            );
            assert!(out.is_empty());
            fs::write(&path, body).unwrap();
        }
    }
}
