use super::*;
use std::fmt::Write;
use wtn_zyme::book::fused::recovery::Check;

pub(super) fn verify(solve: bool) -> Result<Value> {
    let mut a = Agent::open(None).map_err(|_| "cut_init")?;
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let spec = a.request(&json!([45, src])).map_err(|_| "cut_src")?;
    let mut script = std::str::from_utf8(PROOF.1)?.to_owned();
    script.push_str("\n(assert (or\n");
    let mut tested = 0;
    let body = b"deposit p 30\nday\n";
    for start in [0, 2, 8191, 8192, 8193, 65537] {
        let mut seed = vec![b'a'; start];
        if let Some(last) = seed.last_mut() {
            *last = 10;
        }
        let input = json!([
            64,
            114,
            hash(&seed),
            spec[1],
            src,
            [30],
            7,
            [[7, 1, 2, 1]],
            0
        ]);
        let receipt = a
            .request(&json!([64, 117, start, hash(body), input]))
            .map_err(|(code, i)| format!("cut_request/{code}/{i}"))?;
        let mut grant = [0; 32];
        hex::decode_to_slice(receipt[2].as_str().ok_or("cut_grant")?, &mut grant)?;
        let probe = Check::open(&receipt[3], &grant).map_err(|_| "cut_open")?;
        let end = start + body.len();
        for flags in 0..4 {
            let mut data = [&seed[..], body, b"day\n"].concat();
            if start > 0 && flags & 1 != 0 {
                data[0] ^= 1
            }
            if flags & 2 != 0 {
                data[start] ^= 1
            }
            for n in [
                start.saturating_sub(1),
                start,
                start + 1,
                end - 1,
                end,
                end + 4,
            ] {
                let prefix = data.get(..start) == Some(seed.as_slice());
                let same = data.get(start..end) == Some(body.as_slice());
                let mut head = [0; 32];
                hex::decode_to_slice(hash(&data[..n]), &mut head)?;
                let answer = probe
                    .observe(&data[..n], n as u64, &head)
                    .map_err(|_| "cut_compare")?;
                check(
                    answer[6]["retry"] == false
                        && answer[6]["dispatch"] == false
                        && answer[6]["authority"] == json!([]),
                    "cut_effect",
                )?;
                writeln!(
                    &mut script,
                    "(distinct (observe {start} {end} {n} {prefix} {same}) {})",
                    answer[2][0]
                )?;
                writeln!(
                    &mut script,
                    "(distinct (read_to 0 {end} {n}) {})",
                    answer[5]
                )?;
                tested += 1;
            }
        }
    }
    script.push_str("))\n(check-sat)\n");
    let expected = [crate::native::duel::rules::TRACE, b"unsat\n"].concat();
    if solve {
        let verdict = crate::native::pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            script.as_bytes(),
            128,
            "cut_solver",
        )?;
        check(verdict == expected, "cut_verdict")?;
    }
    Ok(json!([
        hash(PROOF.1),
        tested,
        hash(script.as_bytes()),
        hash(&expected)
    ]))
}
