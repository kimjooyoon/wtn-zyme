#[cfg(test)]
mod report_tests;
mod scan;

use std::{
    fs::{self, File, Metadata},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{Duration, SystemTime},
};

pub(super) const TTL: u64 = 3600;
pub(super) const ENTRIES: usize = 1 << 18;
const STAMP: &str = "target/.zyme-ttl-v1";
const PROFILES: [&str; 2] = ["debug", "release"];
pub(super) const PARTS: [&str; 5] = [".fingerprint", "build", "incremental", "deps", "examples"];
pub(super) const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

pub(super) fn leaf(part: &str) -> bool {
    matches!(part, "deps" | "examples")
}

fn require(pass: bool) -> io::Result<()> {
    pass.then_some(()).ok_or(ErrorKind::InvalidData.into())
}

fn regular(path: &Path, device: u64, write: bool) -> io::Result<File> {
    #[cfg(target_os = "macos")]
    const NOFOLLOW_NONBLOCK: i32 = 0x100 | 0x4;
    #[cfg(target_os = "linux")]
    const NOFOLLOW_NONBLOCK: i32 = 0x8000 | 0x800;
    let old = path.symlink_metadata()?;
    require(old.dev() == device && old.is_file() && old.nlink() == 1)?;
    let f = File::options()
        .read(true)
        .write(write)
        .custom_flags(NOFOLLOW_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    require(m.is_file() && m.nlink() == 1 && (m.dev(), m.ino()) == (device, old.ino()))?;
    Ok(f)
}

fn contents(path: &Path, device: u64, limit: u64) -> io::Result<Vec<u8>> {
    let f = regular(path, device, false)?;
    require(f.metadata()?.len() <= limit)?;
    let mut bytes = Vec::new();
    require(f.take(limit + 1).read_to_end(&mut bytes)? as u64 <= limit)?;
    Ok(bytes)
}

fn target(base: &Path, local_only: bool) -> io::Result<Metadata> {
    let root = if local_only {
        base.symlink_metadata()?
    } else {
        base.metadata()?
    };
    require(root.is_dir())?;
    let path = base.join("target");
    let m = path.symlink_metadata()?;
    require(m.is_dir() && m.mode() & 0o022 == 0 && (!local_only || m.dev() == root.dev()))?;
    let tag = path.join("CACHEDIR.TAG");
    require(
        contents(&tag, m.dev(), 1024)?
            .starts_with(b"Signature: 8a477f597d28d172789f06886806bc55\n"),
    )?;
    let manifest = contents(&base.join("Cargo.toml"), root.dev(), 16384)?;
    require(
        std::str::from_utf8(&manifest)
            .map_err(|_| ErrorKind::InvalidData)?
            .lines()
            .any(|s| matches!(s, "name = \"wtn-zyme\"" | "name = \"wtn-zyme-bridge\"")),
    )?;
    Ok(m)
}

fn guard(path: &Path, device: u64, write: bool) -> io::Result<File> {
    let f = regular(path, device, write)?;
    f.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => ErrorKind::WouldBlock,
        fs::TryLockError::Error(_) if write => ErrorKind::WouldBlock,
        fs::TryLockError::Error(_) => ErrorKind::InvalidData,
    })?;
    Ok(f)
}

fn generated(part: &str, name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let Some((prefix, suffix)) = stem.rsplit_once('-') else {
        return false;
    };
    if prefix.is_empty()
        || !prefix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return false;
    }
    if matches!(part, "incremental" | "build" | ".fingerprint") && stem != name {
        return false;
    }
    if stem != name
        && !matches!(
            name.rsplit('.').next(),
            Some("o" | "d" | "rlib" | "rmeta" | "dylib" | "so" | "a" | "dwo" | "bc" | "ll" | "s")
        )
    {
        return false;
    }
    if part == "incremental" {
        suffix.len() == 13
            && suffix
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    } else {
        suffix.len() == 16 && suffix.bytes().all(|c| c.is_ascii_hexdigit())
    }
}

fn cold(m: &Metadata, now: SystemTime) -> io::Result<bool> {
    Ok(now.duration_since(m.modified()?).unwrap_or_default() >= Duration::from_secs(TTL))
}

fn profile(path: &Path, device: u64, now: SystemTime, apply: bool) -> io::Result<[u64; 3]> {
    let locked = scan::candidates(path, device, now)?;
    let decision @ [_, files, bytes] = locked.decision();
    if apply && files != 0 {
        for part in PARTS {
            let folder = path.join(part);
            if !folder.try_exists()? {
                continue;
            }
            require(folder.symlink_metadata()?.is_dir())?;
            for entry in folder.read_dir()? {
                let entry = entry?;
                if !generated(part, &entry.file_name().to_string_lossy()) {
                    continue;
                }
                let item = entry.path();
                let m = item.symlink_metadata()?;
                require(m.dev() == device && cold(&m, now)?)?;
                if !matches!(part, "deps" | "examples") {
                    require(m.is_dir())?;
                    fs::remove_dir_all(item)?;
                } else {
                    require(m.is_file())?;
                    fs::remove_file(item)?;
                }
            }
        }
        return Ok([4, files, bytes]);
    }
    Ok(decision)
}

fn marker(m: &Metadata) -> String {
    format!("{}:{}:{}", m.dev(), m.ino(), m.uid())
}

fn enabled(base: &Path, m: &Metadata) -> io::Result<bool> {
    let path = base.join(STAMP);
    match contents(&path, m.dev(), 128) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        data => require(data? == marker(m).as_bytes())?,
    }
    Ok(true)
}

fn manage(base: &Path, mode: u64, now: SystemTime) -> io::Result<Vec<[u64; 3]>> {
    require(mode <= 4)?;
    let meta = target(base, mode == 4)?;
    let mut live = enabled(base, &meta)?;
    if mode == 4 {
        return Ok(scan::report(base, meta.dev(), now, live));
    }
    if mode == 2 && !live {
        let mut f = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(base.join(STAMP))?;
        f.write_all(marker(&meta).as_bytes())?;
        live = true;
    } else if mode == 3 && live {
        fs::remove_file(base.join(STAMP))?;
        live = false;
    }
    let mut report = vec![[21, TTL, u64::from(live)]];
    for name in PROFILES {
        let dir = base.join("target").join(name);
        let row = match profile(&dir, meta.dev(), now, mode == 1) {
            Ok(x) => x,
            Err(e) if e.kind() == ErrorKind::NotFound && !dir.try_exists()? => [0, 0, 0],
            Err(e) if e.kind() == ErrorKind::WouldBlock => [2, 0, 0],
            Err(_) => [5, 0, 0],
        };
        report.push(row);
    }
    Ok(report)
}

pub fn run(mode: u64) -> io::Result<Vec<[u64; 3]>> {
    manage(&std::env::current_dir()?, mode, SystemTime::now())
}

pub(super) fn queued(base: &Path, program: &str, args: &[String]) {
    if program != "cargo"
        || !base.join(STAMP).is_file()
        || std::env::var_os("CARGO_TARGET_DIR").is_some()
        || args.iter().any(|s| {
            s.starts_with("--target-dir")
                || s.starts_with("--manifest-path")
                || s.starts_with("--profile")
        })
    {
        return;
    }
    let Ok(meta) = target(base, false) else {
        return;
    };
    if enabled(base, &meta).ok() != Some(true) {
        return;
    }
    maintain(base, meta, args, SystemTime::now());
}

fn maintain(base: &Path, meta: Metadata, args: &[String], now: SystemTime) {
    let i = usize::from(args.iter().any(|s| s == "--release" || s == "-r"));
    let dir = base.join("target");
    let current = dir.join(PROFILES[i]);
    if current.symlink_metadata().is_ok_and(|m| m.is_dir())
        && let Ok(lock) = guard(&current.join(LOCKS[0]), meta.dev(), true)
    {
        let _ = lock.set_modified(now);
    }
    let _ = profile(&dir.join(PROFILES[1 - i]), meta.dev(), now, true);
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
    };
    pub(super) const ITEM: &str = "target/debug/deps/libzyme-0123456789abcdef.rlib";
    pub(super) struct Tmp(pub(super) PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    pub(super) fn make(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("zyme-sweep-{tag}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        let t = Tmp(p);
        let d = t.0.join("target/debug");
        fs::create_dir_all(d.join("deps")).unwrap();
        for part in ["target", "target/debug", "target/debug/deps"] {
            fs::set_permissions(t.0.join(part), fs::Permissions::from_mode(0o700)).unwrap();
        }
        for k in LOCKS {
            File::create(d.join(k)).unwrap();
        }
        fs::write(t.0.join("Cargo.toml"), "name = \"wtn-zyme\"\n").unwrap();
        fs::write(
            t.0.join("target/CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n",
        )
        .unwrap();
        fs::write(t.0.join(ITEM), "cold").unwrap();
        fs::write(t.0.join("target/debug/deps/keep"), "keep").unwrap();
        fs::write(t.0.join("target/debug/wtn-zyme"), "exe").unwrap();
        t
    }
    #[test]
    fn locked_recent_and_dry_preserve_files() {
        let t = make("lock");
        let b = &t.0;
        let now = SystemTime::now();
        let later = now + Duration::from_secs(TTL + 5);
        let lock = guard(
            &b.join("target/debug/.cargo-build-lock"),
            target(b, false).unwrap().dev(),
            true,
        )
        .unwrap();
        assert_eq!(manage(b, 1, later).unwrap()[1][0], 2);
        drop(lock);
        assert_eq!(manage(b, 1, now).unwrap()[1][0], 1);
        let trial = manage(b, 0, later).unwrap();
        assert_eq!(trial[1][..2], [3, 1]);
        assert!(b.join(ITEM).exists());
        assert_eq!(manage(b, 1, later).unwrap()[1][..2], [4, 1]);
        assert!(!b.join(ITEM).exists());
        assert!(b.join("target/debug/deps/keep").exists());
        assert!(b.join("target/debug/wtn-zyme").exists());
        assert_eq!(manage(b, 1, later).unwrap()[1][1], 0);
    }
    #[test]
    fn enrollment_is_bound_to_target_and_recent_child_blocks_expiry() {
        let t = make("stamp");
        let b = &t.0;
        let now = SystemTime::now();
        let limit = now + Duration::from_secs(TTL);
        assert_eq!(manage(b, 2, now).unwrap()[0][2], 1);
        assert_eq!(manage(b, 3, now).unwrap()[0][2], 0);
        let file = File::options().write(true).open(b.join(ITEM)).unwrap();
        file.set_modified(now).unwrap();
        assert!(!cold(&file.metadata().unwrap(), limit - Duration::from_secs(1)).unwrap());
        assert!(cold(&file.metadata().unwrap(), limit).unwrap());
        file.set_modified(limit).unwrap();
        assert_eq!(manage(b, 1, limit).unwrap()[1][0], 1);
        fs::write(b.join(STAMP), "mismatch").unwrap();
        assert!(manage(b, 1, limit + Duration::from_secs(TTL)).is_err());
        assert!(b.join(ITEM).is_file());
    }
    #[test]
    fn links_and_bad_tags_are_not_cache() {
        let t = make("alias");
        let b = &t.0;
        let future = SystemTime::now() + Duration::from_secs(TTL + 2);
        symlink(
            b.join("Cargo.toml"),
            b.join("target/debug/deps/m-1111111111111111"),
        )
        .unwrap();
        assert_eq!(manage(b, 1, future).unwrap()[1][0], 5);
        assert!(b.join(ITEM).is_file());
        fs::write(b.join("target/CACHEDIR.TAG"), "invalid").unwrap();
        assert!(manage(b, 1, future).is_err());
        assert!(b.join("Cargo.toml").is_file());
    }
    #[test]
    fn queue_renews_selected_profile_and_only_expires_cold_peer() {
        let t = make("queue");
        let b = &t.0;
        let now = SystemTime::now() + Duration::from_secs(TTL + 2);
        let aux = b.join("target/debug/deps/key-0123456789abcdef.ledger");
        fs::write(&aux, "private").unwrap();
        maintain(b, target(b, false).unwrap(), &[], now);
        assert_eq!(manage(b, 1, now).unwrap()[1][0], 1);
        maintain(
            b,
            target(b, false).unwrap(),
            &["--release".into()],
            now + Duration::from_secs(TTL + 1),
        );
        assert!(!b.join(ITEM).exists());
        assert!(aux.exists());
    }
}
