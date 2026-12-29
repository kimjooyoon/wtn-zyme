use super::*;
use wtn_zyme::book::phase::batch::{self, Batch};
use wtn_zyme::book::phase::sweep::{FRAME, MAX_READS, MAX_REPLY, Sweep};
use wtn_zyme::book::phase::{matrix, source};

#[cfg(test)]
mod program;
#[cfg(test)]
mod selectors;
#[cfg(test)]
mod snapshot;
#[cfg(test)]
mod table;

fn claim(id: u16, buf: &mut [u8; 6]) -> &str {
    let (mut n, mut pos) = (id, buf.len());
    loop {
        pos -= 1;
        buf[pos] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf[pos - 1] = b'c';
    std::str::from_utf8(&buf[pos - 1..]).expect("ascii")
}

impl Host {
    pub fn phase_sweep(
        mode: &str,
        root: &Path,
        grant: &[String],
        input: impl std::io::BufRead,
        mut output: impl Write,
    ) -> R<()> {
        let (pin, grant) = match (mode, grant) {
            ("138" | "140", [pin, rest @ ..]) => (Some(pin), rest),
            ("138" | "140", _) => return Err((27, 2)),
            _ => (None, grant),
        };
        let [tag, lo, hi, reads, bytes] = grant else {
            return Err((27, 2));
        };
        let scope = Scope::read_claims(&[lo.clone(), hi.clone()])?;
        let limit = |s: &str, max: usize| {
            s.parse::<usize>()
                .ok()
                .filter(|v| (1..=max).contains(v) && v.to_string() == s)
                .ok_or((27, 2))
        };
        let reads = limit(reads, MAX_READS)?;
        let bytes = limit(bytes, MAX_REPLY)?;
        let approved = revision(tag).map_err(|_| (27, 2))?;
        if hex::encode(approved) != *tag {
            return Err((27, 2));
        }
        let (code, frame, approved) = if let Some(pin) = pin {
            let rev = revision(pin).map_err(|_| (27, 2))?;
            if hex::encode(rev) != *pin {
                return Err((27, 2));
            }
            if mode == "140" {
                let (tag, data) = source::read(&rev, input)?.release(&approved)?;
                (data[0], data, tag)
            } else {
                let plan = batch::snapshot::compile(&rev, input, bytes)?;
                let (op, seal, data) = plan.release(&approved)?;
                (op, data, revision(&seal)?)
            }
        } else {
            let (code, max) = match mode {
                "126" => (126, FRAME),
                "135" => (135, matrix::MAX_FRAME),
                "127" => (127, batch::MAX_FRAME),
                "130" => (130, batch::MAX_FRAME),
                "141" => (source::LITERAL, source::MAX_FRAME),
                _ => return Err((27, 2)),
            };
            let mut frame = Vec::with_capacity(FRAME + 1);
            input
                .take((max + 1) as u64)
                .read_to_end(&mut frame)
                .map_err(|_| (11, 0))?;
            (code, frame, approved)
        };
        let open = |bounds, positions, limit| {
            scope.permit_phases(bounds)?;
            if positions > reads || limit > bytes {
                return Err((18, 0));
            }
            Self::access(root, scope, false)
        };
        let (answer, _) = if code == source::LITERAL {
            let literal = source::Literal::open(&frame, &approved)?;
            open(literal.bounds(), literal.reads(), bytes)?.phase_view(
                literal.revision(),
                true,
                |book| literal.indexed(book),
                |doc| literal.render(doc.day, lookup(doc)),
            )?
        } else if code == 112 {
            let plan = Plan::open(&frame, &approved)?;
            let reads = plan.shape()[0] * plan.names().count();
            open(plan.bounds(), reads, bytes)?.phase_answer(&plan, true)?
        } else if code == 135 {
            let m = matrix::Matrix::open(&frame, &approved)?;
            open(m.bounds(), m.positions(), m.limit())?.phase_view(
                m.revision(),
                true,
                |book| m.indexed(book),
                |doc| m.snapshot(doc.day, lookup(doc)),
            )?
        } else if code != 126 {
            let batch = if code == 130 {
                batch::runs::direct(&frame, &approved)?
            } else {
                Batch::open(&frame, &approved)?
            };
            open(batch.bounds(), batch.positions(), batch.limit())?.phase_view(
                batch.revision(),
                true,
                |book| batch.indexed(book),
                |doc| batch.snapshot(doc.day, lookup(doc)),
            )?
        } else {
            let sweep = Sweep::open(&frame, &approved)?;
            open(sweep.bounds(), sweep.positions(), sweep.limit())?.phase_view(
                sweep.revision(),
                true,
                |book| sweep.indexed(book),
                |doc| sweep.snapshot(doc.day, lookup(doc)),
            )?
        };
        if answer.len() > bytes {
            return Err((4, 0));
        }
        output
            .write_all(&answer)
            .and_then(|_| output.flush())
            .map_err(|_| (11, 0))
    }
}

pub(super) fn lookup(doc: &Ledger) -> impl FnMut(u16) -> Option<&'static str> + '_ {
    let mut phase = doc.phase_labels();
    let mut name = [0; 6];
    move |id| phase(claim(id, &mut name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::matched::check::Scratch;
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use wtn_zyme::book::phase::sweep::seal;

    #[test]
    fn decimal_names_match_all_claim_ids() {
        let mut buf = [0; 6];
        for i in 0..=u16::MAX {
            assert_eq!(claim(i, &mut buf), format!("c{i}"));
        }
    }

    fn issue(data: &[u8], limit: usize) -> (Vec<u8>, Vec<String>) {
        let request = json!([
            64,
            126,
            hex::encode(Sha256::digest(data)),
            [256, 256, -64, 5],
            limit
        ]);
        let reply = wtn_zyme::Agent::open(None)
            .unwrap()
            .request(&request)
            .unwrap();
        let raw = hex::decode(reply[5].as_str().unwrap()).unwrap();
        let auth = [
            hex::encode(seal(&raw)),
            "0".into(),
            "511".into(),
            "1280".into(),
            limit.to_string(),
        ];
        (raw, auth.to_vec())
    }

    fn irregular(data: &[u8], limit: usize) -> (Vec<u8>, Vec<String>) {
        let req = json!([
            64,
            127,
            hex::encode(Sha256::digest(data)),
            [[5, 3], [11, 1], [4, 2, 0, 2], [6, 3]],
            limit
        ]);
        let reply = wtn_zyme::Agent::open(None).unwrap().request(&req).unwrap();
        assert_eq!(reply[1], 127);
        let raw = hex::decode(reply[5].as_str().unwrap()).unwrap();
        let tag = reply[4].as_str().unwrap().to_owned();
        (
            raw,
            vec![tag, "4".into(), "11".into(), "11".into(), limit.to_string()],
        )
    }

    #[test]
    fn mixed_requires_host_budget_before_open_and_exact_snapshot_before_any_reply() {
        let root = Scratch::new();
        let file = root.0.join("market.deals");
        let (f, a) = irregular(b"", 2048);
        let deny = |op: &str, raw: &[u8], args: &[String], code| {
            let mut output = vec![];
            assert_eq!(
                Host::phase_sweep(op, &root.0, args, raw, &mut output)
                    .unwrap_err()
                    .0,
                code
            );
            assert!(output.is_empty())
        };
        for (index, bad) in [(1, "5"), (2, "10"), (3, "10"), (4, "2047")] {
            let mut args = a.clone();
            args[index] = bad.into();
            deny("127", &f, &args, 18)
        }
        for n in 0..f.len() {
            let code = if n >= 42 && (n - 38).is_multiple_of(4) {
                31
            } else {
                27
            };
            deny("127", &f[..n], &a, code)
        }
        deny("126", &f, &a, 27);
        let (prior, args) = issue(b"", 4096);
        deny("127", &prior, &args, 27);
        assert!(!file.exists());
        fs::write(
            &file,
            "deposit a0 100\ndeposit a1 50\noffer c5 a0 20\nclaim c5 a1\nday\n",
        )
        .unwrap();
        deny("127", &f, &a, 10);
        for text in [
            "deposit a0 100\noffer c5 a0 20\noffer c11 a0 20\ncancel c11 a0\n",
            "deposit a0 100\ndeposit a1 80\noffer c5 a0 20\nclaim c5 a1\nday\n",
        ] {
            fs::write(&file, text).unwrap();
            let mut host =
                Host::access(&root.0, Scope::read_claims(&a[1..3]).unwrap(), false).unwrap();
            let (ledger, _) = host.store.read_versioned().unwrap();
            deny("127", &f, &a, 19);
            let (bad, args) = irregular(text.as_bytes(), 62);
            deny("127", &bad, &args, 4);
            let (bytes, grant) = irregular(text.as_bytes(), 2048);
            let mut actual = vec![];
            Host::phase_sweep("127", &root.0, &grant, &bytes[..], &mut actual).unwrap();
            let mut expected = vec![];
            for (lo, len) in [(5, 3), (11, 1), (4, 2), (4, 2), (6, 3)] {
                let mut counts = std::collections::BTreeMap::new();
                for id in lo..lo + len {
                    let label = ledger.phase_labels()(&format!("c{id}")).unwrap_or("missing");
                    *counts.entry(label).or_insert(0) += 1;
                }
                serde_json::to_writer(&mut expected, &json!({"counts":counts,"day":ledger.day}))
                    .unwrap();
                expected.push(10)
            }
            assert_eq!(actual, expected);
            assert_eq!(fs::read_to_string(&file).unwrap(), text)
        }
    }

    #[test]
    fn approval_limits_and_bytes_are_checked_before_open() {
        let root = Scratch::new();
        let file = root.0.join("market.deals");
        let (bytes, auth) = issue(b"", 4096);
        let mut out = Vec::new();
        let mut ask = |frame: &[u8], args: &[String]| {
            Host::phase_sweep("126", &root.0, args, frame, &mut out)
                .unwrap_err()
                .0
        };
        for n in 0..bytes.len() {
            assert_eq!(ask(&bytes[..n], &auth), 27)
        }
        assert_eq!(ask(&[&bytes[..], &[0]].concat(), &auth), 27);
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 1;
            assert_eq!(ask(&bad, &auth), if i < 2 { 27 } else { 31 });
        }
        for (i, value) in [(1, "1"), (2, "510"), (3, "1279"), (4, "4095")] {
            let mut a = auth.clone();
            a[i] = value.into();
            assert_eq!(ask(&bytes, &a), 18);
        }
        for i in 0..auth.len() {
            assert_eq!(ask(&bytes, &auth[..i]), 27)
        }
        assert!(!file.exists());
        fs::write(&file, b"day\n").unwrap();
        assert_eq!(ask(&bytes, &auth), 19);
        let (bytes, auth) = issue(b"day\n", 65);
        assert_eq!(ask(&bytes, &auth), 4);
        fs::write(&file, b"deposit a0 10").unwrap();
        assert_eq!(ask(&bytes, &auth), 10);
        assert!(out.is_empty());
    }

    #[test]
    fn descending_windows_match_individual_snapshots_including_later_phases() {
        let root = Scratch::new();
        let file = root.0.join("market.deals");
        for text in [
            "",
            "deposit a0 200\noffer c500 a0 20\noffer c211 a0 20\ncancel c211 a0\n",
            "deposit name 500\ndeposit a1 500\noffer c15 name 20\noffer c64 name 20\nclaim c64 a1\nday\n",
        ] {
            fs::write(&file, text).unwrap();
            let (raw, auth) = issue(text.as_bytes(), 4096);
            let mut out = Vec::new();
            Host::phase_sweep("126", &root.0, &auth, &raw[..], &mut out).unwrap();
            let mut want = Vec::new();
            let mut host =
                Host::access(&root.0, Scope::read_claims(&auth[1..3]).unwrap(), false).unwrap();
            let (doc, _) = host.store.read_versioned().unwrap();
            for first in [256, 192, 128, 64, 0] {
                let q = json!([
                    64,
                    112,
                    hex::encode(Sha256::digest(text.as_bytes())),
                    1,
                    [[first, 1, 256, 1]],
                    256
                ]);
                let r = wtn_zyme::Agent::open(None).unwrap().request(&q).unwrap();
                let buf = hex::decode(r[5].as_str().unwrap()).unwrap();
                let plan = Plan::open(&buf, &revision(r[4].as_str().unwrap()).unwrap()).unwrap();
                want.extend(render(&plan, doc).unwrap());
            }
            assert_eq!(out, want);
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
    }
}
