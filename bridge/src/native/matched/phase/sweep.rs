use super::*;
use wtn_zyme::book::phase::sweep::{FRAME, MAX_READS, MAX_REPLY, Sweep};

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
        root: &Path,
        grant: &[String],
        input: impl Read,
        mut output: impl Write,
    ) -> R<()> {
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
        let mut frame = Vec::with_capacity(FRAME + 1);
        input
            .take((FRAME + 1) as u64)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 0))?;
        let sweep = Sweep::open(&frame, &approved)?;
        scope.permit_phases(sweep.bounds())?;
        if sweep.positions() > reads || sweep.limit() > bytes {
            return Err((18, 0));
        }
        let mut host = Self::access(root, scope, false)?;
        let (answer, _) = host.phase_view(
            sweep.revision(),
            true,
            |book| sweep.indexed(book),
            |doc| {
                let mut name = [0; 6];
                let mut phase = doc.phase_labels();
                sweep.snapshot(doc.day, |id| phase(claim(id, &mut name)))
            },
        )?;
        output
            .write_all(&answer)
            .and_then(|_| output.flush())
            .map_err(|_| (11, 0))
    }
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

    #[test]
    fn approval_limits_and_bytes_are_checked_before_open() {
        let root = Scratch::new();
        let file = root.0.join("market.deals");
        let (bytes, auth) = issue(b"", 4096);
        let mut out = Vec::new();
        let mut ask = |frame: &[u8], args: &[String]| {
            Host::phase_sweep(&root.0, args, frame, &mut out)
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
            Host::phase_sweep(&root.0, &auth, &raw[..], &mut out).unwrap();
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
