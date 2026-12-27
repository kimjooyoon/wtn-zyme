use super::*;
use std::os::unix::fs::DirBuilderExt;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "zyme-commit-{}-{}",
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

pub(super) struct Interrupt {
    pub(super) limit: usize,
    pub(super) written: usize,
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
fn funded_targets_are_checked_before_the_first_write() {
    let scope = Scope::parse(
        "3",
        &[
            511,
            0,
            65535,
            0,
            65535,
            0,
            65535,
            1 << 56,
            4000000000,
            65536,
        ]
        .map(|v: u64| v.to_string()),
    )
    .unwrap();
    let names = |s: &str| validate(s.to_owned(), &scope).unwrap().names;
    let mut book = wtn_zyme::book::Book::<64, true>::default();
    let ids =
        names("deposit a0 1\ngrant a63 1\npay a12 a64 2\npay a13 a65535 3\ndeposit a65535 3\n");
    assert!(targets(&ids).eq([0, 63, 64, 65535]));
    assert!(funded(
        &book,
        &names("offer c5 a2 4\ncancel c5 a2\nwithdraw a2 2\n")
    ));
    for id in [0, 63, 64, 65535] {
        assert!(!funded(&book, &ids));
        assert_eq!(book.apply([2 + (id & 1), id, 0, 5]).unwrap()[0], 1);
    }
    assert!(funded(&book, &ids));
    assert_eq!(book.apply([4, 64, 0, 5]).unwrap()[0], 1);
    assert!(!funded(&book, &ids));
    assert!(!funded(&book, &names("deposit a64 5\npay a63 a64 3\n")));
    assert!(funded(&book, &names("pay a64 a63 3\n")));
    let bits = vec![u64::MAX; 1024];
    assert!(targets(&bits).eq(0..=u16::MAX));
}

#[test]
fn folded_permissions_agree_with_checked_lines_and_expanded_queries() {
    use serde_json::json;
    use wtn_zyme::{Agent, book::program::Program};
    let mut agent = Agent::open(None).unwrap();
    let revision = hex::encode([0; 32]);
    let rows = json!([
        3,
        7,
        [
            [2, 10, 0, 200],
            [3, 11, 0, 80],
            [5, 10, 21, 24],
            [6, 10, 21, 0],
            [5, 10, 24, 8],
            [7, 10, 30, 10]
        ],
        [[7, 11, 32, 6]]
    ]);
    let reads = json!([2, 7, [[2], [10], [17, 99]]]);
    let reply = agent
        .request(&json!([64, 78, revision, rows, reads]))
        .unwrap();
    let tag: [u8; 32] = hex::decode(reply[1][3].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let open = || Program::open(&[0; 32], &tag, reply[3].as_str().unwrap().as_bytes()).unwrap();
    let program = open();
    let (body, ids) = open().into_parts();
    let ids = ids.collect::<Vec<_>>();
    let boundaries = [
        (237, 236),
        (2, 3),
        (17, 16),
        (21, 22),
        (24, 23),
        (30, 31),
        (32, 31),
        (328, 327),
        (200, 199),
        (7, 6),
    ];
    for denied in 0..1024 {
        let words: [u64; 10] = std::array::from_fn(|i| {
            if denied & (1 << i) == 0 {
                boundaries[i].0
            } else {
                boundaries[i].1
            }
        });
        let scope = Scope::parse("3", &words.map(|v| v.to_string())).unwrap();
        let permitted = validate(body.clone(), &scope).is_ok()
            && ids
                .iter()
                .enumerate()
                .all(|(i, &(who, _))| scope.permit([0, who.into(), 0, 0], 0, i).is_ok());
        assert_eq!(program.covers(&scope.words()), permitted);
        assert_eq!(permitted, denied == 0);
        let result = agent
            .request(&json!([64, 79, revision, rows, reads, words]))
            .unwrap();
        assert_eq!(result[4], denied);
    }
}
