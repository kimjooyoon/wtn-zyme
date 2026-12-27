use super::*;

pub(super) fn commit(
    dir: &Path,
    scope: Scope,
    expected: Revision,
    batch: Writes,
    ids: impl ExactSizeIterator<Item = Query>,
    period: usize,
    mut out: impl Write,
) -> R<()> {
    let n = batch.n;
    let mut host = Host::open(dir, scope)?;
    let (revision, mut retained) = host.commit_matched(true, expected, batch)?;
    let doc = retained
        .retained(&revision)
        .map_err(|_| (21, 0))?
        .ok_or((21, 0))?;
    let wire = cycle::packet(doc, ids, period).map_err(|(_, at)| (21, at))?;
    writeln!(out, "{{\"added\":{n}}}")
        .and_then(|_| out.write_all(&wire))
        .and_then(|_| out.flush())
        .map_err(|_| (21, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "zyme-retained-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn scope() -> Scope {
        Scope::parse(
            "3",
            &[5, 9, 9, 0, 0, 0, 0, 100, 100, 1].map(|v| v.to_string()),
        )
        .unwrap()
    }

    fn submit<const PACKED: bool>(dir: &Path, out: impl Write) -> R<()> {
        let rev = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let task = json!([64, 101, rev, [3, 1, [], [[2, 9, 0, 100]]], [2, 17, [[9]]]]);
        let plan = wtn_zyme::Agent::open(None).unwrap().request(&task).unwrap();
        assert_eq!(plan[1][0], 101);
        let tag = revision(plan[1][3].as_str().unwrap())?;
        Host::commit_program::<PACKED>(
            dir,
            scope(),
            revision(rev)?,
            tag,
            plan[3].as_str().unwrap().as_bytes(),
            out,
        )
    }

    struct Interrupt {
        limit: usize,
        written: usize,
    }

    impl Write for Interrupt {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let take = bytes.len().min(self.limit - self.written);
            if take == 0 {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            self.written += take;
            Ok(take)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn all_output_faults_are_uncertain_and_the_old_revision_cannot_commit_twice() {
        for limit in [0, 1, 12, 13, 14, 22, usize::MAX] {
            let root = Scratch::new();
            let path = root.0.join("market.deals");
            let mut other = Vec::new();
            assert_eq!(submit::<false>(&root.0, &mut other), Err((31, 0)));
            assert!(other.is_empty() && !path.exists());
            let mut writer = Interrupt { limit, written: 0 };
            assert_eq!(submit::<true>(&root.0, &mut writer), Err((21, 0)));
            assert!(writer.written <= limit);
            assert_eq!(fs::read(&path).unwrap(), b"deposit a9 100\n");
            assert_eq!(submit::<true>(&root.0, &mut other), Err((19, 0)));
            assert!(other.is_empty());
            assert_eq!(fs::read(path).unwrap(), b"deposit a9 100\n");
        }
    }

    #[test]
    fn saved_windows_replay_the_committed_value_after_a_later_append() {
        let root = Scratch::new();
        let mut bytes = Vec::new();
        submit::<true>(&root.0, &mut bytes).unwrap();
        let frame = bytes.strip_prefix(b"{\"added\":1}\n").unwrap();
        let mut host = Host::open(&root.0, scope()).unwrap();
        let (_, rev) = host.store.read_versioned().unwrap();
        host.matched_add(
            true,
            revision(&rev).unwrap(),
            &b"deposit a9 3\n"[..],
            Vec::new(),
        )
        .unwrap();
        let mut fresh = Vec::new();
        host.matched_read(true, false, &b"balance a9\n"[..], &mut fresh)
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fresh).unwrap()["has"],
            103
        );
        let mut page = Vec::new();
        wtn_zyme::book::period::expand(frame, 16, 1, 1024, &mut page).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&page).unwrap()["has"],
            100
        );
    }
}
