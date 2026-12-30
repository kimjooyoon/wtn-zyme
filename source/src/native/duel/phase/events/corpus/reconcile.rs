use super::*;
use wtn_zyme::book::{
    effects::forecast::RECORD_BYTES,
    fused::history::reconcile::{MAX_REPORT, pin},
};

pub(super) struct Replay<'a> {
    image: Option<&'a str>,
    saved: Vec<u8>,
    cap: usize,
    verbs: u64,
}

impl<'a> Replay<'a> {
    pub(super) fn new(image: Option<&'a str>) -> Self {
        Self {
            image,
            saved: Vec::new(),
            cap: 0,
            verbs: 0,
        }
    }
    pub(super) fn issue(
        &self,
        zy: &Path,
        dir: &Path,
        seed: &[u8],
        u: &Unit,
    ) -> Result<Option<Vec<u8>>> {
        let mut cmd = Command::new(zy);
        cmd.arg("151")
            .arg(seed.len().to_string())
            .arg("114")
            .args(&u.words);
        let res = launch::capture(cmd, dir, &[seed, &u.frame].concat(), RECORD_BYTES)?;
        launch::image(dir, seed)?;
        if res.status.success() {
            check(
                res.stderr.is_empty() && res.stdout.len() == RECORD_BYTES,
                "record_success",
            )?;
            return Ok(Some(res.stdout));
        }
        let e: Value = serde_json::from_slice(&res.stderr)?;
        check(
            res.status.code() == Some(1)
                && res.stdout.is_empty()
                && e[0] == -1
                && e[1] == 26
                && e[2]
                    .as_u64()
                    .is_some_and(|i| (1..=u.writes as u64).contains(&i)),
            "record_reject",
        )?;
        Ok(None)
    }
    pub(super) fn observe(
        &mut self,
        issued: Option<Vec<u8>>,
        u: &Unit,
        post: &[u8],
        expected: Option<(&Vec<u8>, &Vec<u8>)>,
    ) -> Result<()> {
        match (issued, expected) {
            (None, None) => Ok(()),
            (Some(v), Some((ack, view))) => {
                let reply = [ack.as_slice(), view.as_slice()].concat();
                check(
                    v[..3] == [151, 1, 114]
                        && Some(hex::encode(&v[3..35]).as_str()) == self.image
                        && hex::encode(&v[35..67]) == u.words[1]
                        && hex::encode(&v[67..99]) == hash(post)
                        && v[99..103] == u32::try_from(reply.len())?.to_le_bytes()
                        && hex::encode(&v[103..]) == hash(&reply),
                    "record_wtn",
                )?;
                self.cap += reply.len();
                self.verbs |= u.verbs;
                self.saved.extend(v);
                Ok(())
            }
            _ => Err("record_pair".into()),
        }
    }
    pub(super) fn verify(self, zy: &Path, ledger: &[u8], tickets: &[Value]) -> Result<()> {
        let n = tickets.len().to_string();
        let seal = pin(&n, &self.saved[..]).map_err(|_| "record_pin")?;
        check(seal[3] == hash(&self.saved), "record_id")?;
        let mut a = Agent::open(None).map_err(|_| "record_init")?;
        let joined = a
            .request(&json!([64, 117, tickets]))
            .map_err(|_| "record_join")?;
        let full = a
            .request(&json!([64, 120, joined, [7, [[8, -1, 9, 1]]], 65536]))
            .map_err(|_| "record_read")?;
        let frame = hex::decode(full[4].as_str().ok_or("record_wire")?)?;
        let dir = launch::fresh(&[])?;
        let raw = [ledger, &frame].concat();
        let key = joined[2].as_str().ok_or("sequence_ticket")?;
        let size = ledger.len().to_string();
        let quote =
            wtn_zyme::book::fused::history::sequence::Sequence::read(&n, key, &size, &raw[..])
                .and_then(|s| s.quote())
                .map_err(|_| "sequence_quote")?;
        let mut cmd = Command::new(zy);
        let end = hash(ledger);
        let rows = ledger.iter().filter(|b| **b == 10).count();
        let positions = full[3][1].as_u64().ok_or("sequence_positions")?;
        check(
            quote
                == json!([
                    64,
                    152,
                    tickets.len(),
                    key,
                    end,
                    ledger.len(),
                    self.verbs,
                    rows,
                    15,
                    0,
                    8,
                    positions,
                    self.saved.len(),
                    false
                ]),
            "sequence_limits",
        )?;
        cmd.args([
            "152",
            &n,
            key,
            &end,
            &size,
            &self.cap.to_string(),
            &self.verbs.to_string(),
            &rows.to_string(),
            "15",
            "0",
            "8",
            &positions.to_string(),
        ]);
        let chain = launch::capture(cmd, &dir.0, &raw, self.saved.len())?;
        check(
            chain.status.success() && chain.stderr.is_empty() && chain.stdout == self.saved,
            "sequence_records",
        )?;
        launch::image(&dir.0, &[])?;
        let mut input = self.saved;
        input.extend(frame);
        let data = [ledger, b"day\n"].concat();
        let dir = launch::fresh(&data)?;
        let mut cmd = Command::new(zy);
        cmd.arg("150")
            .arg(&dir.0)
            .arg(n)
            .arg(seal[3].as_str().ok_or("record_grant")?)
            .arg(joined[2].as_str().ok_or("record_key")?)
            .arg(hash(&data))
            .arg(data.len().to_string())
            .arg(self.cap.to_string())
            .args(["15", "0", "8"]);
        let reply = launch::capture(cmd, &dir.0, &input, MAX_REPORT)?;
        let exact = json!([
            64,
            150,
            true,
            tickets.len(),
            null,
            0,
            ledger.len(),
            joined[2],
            seal[3],
            hash(&data),
            false
        ]);
        check(
            reply.status.success()
                && reply.stderr.is_empty()
                && reply.stdout == format!("{exact}\n").as_bytes(),
            "reconcile_report",
        )?;
        launch::image(&dir.0, &data)
    }
}
