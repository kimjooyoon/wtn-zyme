use super::*;
use std::io::Seek;
use wtn_zyme::book::fused::recovery::{CAP, Check, WIRE};

impl Host {
    pub fn observe_events(
        root: &Path,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let [grant, cap] = words else {
            return Err((27, 2));
        };
        let limit = cap
            .parse::<u64>()
            .ok()
            .filter(|n| *n <= CAP)
            .ok_or((18, 0))?;
        let approved = revision(grant)?;
        let mut buf = Vec::new();
        input
            .take(WIRE as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| (11, 0))?;
        if buf.len() > WIRE {
            return Err((4, 0));
        }
        let plan = serde_json::from_slice(&buf).map_err(|_| (13, 0))?;
        let check = Check::open(&plan, &approved)?;
        drop(plan);
        drop(buf);
        let mut host = Self::access(root, Scope::parse("0", &[])?, false)?;
        let (mut guard, size) = host.guard(true, limit)?;
        let (_, version) = host.store.read_versioned().map_err(|_| (10, 0))?;
        guard.rewind().map_err(|_| (11, 0))?;
        let answer = check.observe(&guard, size, &revision(&version)?)?;
        if identity(&host.file)? != host.identity
            || guard.metadata().map_err(|_| (11, 0))?.len() != size
        {
            return Err((19, 0));
        }
        drop(guard);
        let bytes = serde_json::to_vec(&answer).map_err(|_| (13, 0))?;
        out.write_all(&bytes)
            .and_then(|_| out.write_all(b"\n"))
            .and_then(|_| out.flush())
            .map_err(|_| (11, 0))
    }
}
