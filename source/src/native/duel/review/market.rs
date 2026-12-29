use std::{
    fs::{self, File},
    io,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileExt, MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::Command,
};

pub(super) const IMAGE: &[u8] = b"deposit buyer 100
offer left buyer 21 maker
offer middle buyer 40 peer
offer right buyer 21 maker
";

pub(super) fn pinned(path: &Path, expected: &[u8]) -> crate::Result<File> {
    let entry = path.symlink_metadata()?;
    if !entry.is_file() || entry.nlink() != 1 || entry.len() != expected.len() as u64 {
        return Err("receipt_market_file".into());
    }
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || (meta.dev(), meta.ino()) != (entry.dev(), entry.ino()) {
        return Err("receipt_market_identity".into());
    }
    let mut bytes = vec![0; expected.len()];
    file.read_exact_at(&mut bytes, 0)?;
    if bytes != expected || file.metadata()?.len() != expected.len() as u64 {
        return Err("receipt_market_bytes".into());
    }
    Ok(file)
}

pub(super) fn open(root: &Path, bin: &Path) -> crate::Result<Command> {
    checked(root, bin, IMAGE)
}

pub(super) fn mixed() -> Vec<u8> {
    [IMAGE, b"deposit source 100\noffer j0 source 12 buyer\noffer j1 source 23 buyer\noffer j2 source 34 buyer\n"].concat()
}

pub(super) fn paid() -> Vec<u8> {
    let proof = crate::hash(b"x");
    format!("deposit buyer 200\ndeposit maker 100\noffer left buyer 21 maker sha256-{proof}\noffer middle buyer 40 maker sha256-{proof}\noffer right buyer 21 maker sha256-{proof}\noffer wait buyer 40 maker sha256-{proof}\nprove left maker 78\nreuse middle maker left\nreuse right maker left\n").into_bytes()
}

pub(super) fn checked(root: &Path, bin: &Path, image: &[u8]) -> crate::Result<Command> {
    pair(root, bin, image, None)
}

pub(super) fn pair(
    root: &Path,
    bin: &Path,
    image: &[u8],
    public_needs: Option<&[u8]>,
) -> crate::Result<Command> {
    if !bin.is_absolute() || !root.symlink_metadata()?.is_dir() {
        return Err("receipt_market_root".into());
    }
    let files = [
        pinned(&root.join("market.needs"), public_needs.unwrap_or_default())?,
        pinned(&root.join("market.deals"), image)?,
    ];
    let mut entries = fs::read_dir(root)?;
    for _ in 0..2 {
        let name = entries.next().ok_or("receipt_market_entries")??.file_name();
        if name != "market.needs" && name != "market.deals" {
            return Err("receipt_market_name".into());
        }
    }
    if entries.next().is_some() {
        return Err("receipt_market_entries".into());
    }
    let fds = files.each_ref().map(AsRawFd::as_raw_fd);
    if fds.iter().any(|&fd| fd < 3) {
        return Err("receipt_market_fds".into());
    }
    let mut cmd = Command::new(bin);
    cmd.current_dir(root)
        .args([".", "mcp", "--market-fds"])
        .args(fds.map(|fd| fd.to_string()));
    if public_needs.is_none() {
        cmd.args(["--ledger-buyer", "buyer", "0"]);
    }
    unsafe {
        cmd.pre_exec(move || {
            for file in &files {
                if libc::fcntl(file.as_raw_fd(), libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::{DirBuilderExt, symlink},
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "zyme-receipt-{}-{:?}-{now}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            let dir = Self(path);
            fs::write(dir.0.join("market.needs"), b"").unwrap();
            fs::write(dir.0.join("market.deals"), IMAGE).unwrap();
            dir
        }

        fn command(&self) -> crate::Result<Command> {
            open(&self.0, Path::new("/fixture/wtn"))
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn zero_budget_and_read_only_descriptors() {
        let dir = Temp::new();
        let cmd = dir.command().unwrap();
        assert_eq!(cmd.get_program(), "/fixture/wtn");
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        let [
            ".",
            "mcp",
            "--market-fds",
            needs,
            deals,
            "--ledger-buyer",
            "buyer",
            "0",
        ] = args.as_slice()
        else {
            panic!("receipt_market_arguments");
        };
        assert_ne!(needs, deals);
        for fd in [needs, deals] {
            let n = fd.parse::<i32>().unwrap();
            assert!(n >= 3);
            let flags = unsafe { libc::fcntl(n, libc::F_GETFL) };
            assert!(flags >= 0);
            assert_eq!(flags & libc::O_ACCMODE, libc::O_RDONLY);
        }
        assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), IMAGE);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }

    #[test]
    fn missing_or_wrong_body_is_never_repaired() {
        let dir = Temp::new();
        let needs = dir.0.join("market.needs");
        let deals = dir.0.join("market.deals");
        fs::remove_file(&needs).unwrap();
        assert!(dir.command().is_err());
        assert!(!needs.exists());
        fs::write(&needs, b"\n").unwrap();
        assert!(dir.command().is_err());
        assert_eq!(fs::read(&needs).unwrap(), b"\n");
        fs::write(&needs, b"").unwrap();
        let mut wrong = IMAGE.to_vec();
        wrong[0] = b'D';
        for bytes in [&wrong[..], &IMAGE[..IMAGE.len() - 1]] {
            fs::write(&deals, bytes).unwrap();
            assert!(dir.command().is_err());
            assert_eq!(fs::read(&deals).unwrap(), bytes);
        }
        fs::remove_file(&deals).unwrap();
        assert!(dir.command().is_err());
        assert!(!deals.exists());
        fs::create_dir(&deals).unwrap();
        assert!(dir.command().is_err());
    }

    #[test]
    fn exact_bytes_through_aliases_are_refused() {
        let other = Temp::new();
        for name in ["market.needs", "market.deals"] {
            let dir = Temp::new();
            let path = dir.0.join(name);
            fs::remove_file(&path).unwrap();
            symlink(other.0.join(name), &path).unwrap();
            assert!(dir.command().is_err());
            fs::remove_file(&path).unwrap();
            fs::hard_link(other.0.join(name), &path).unwrap();
            assert!(dir.command().is_err());
        }
        let dir = Temp::new();
        let alias = dir.0.join("alias");
        symlink(&other.0, &alias).unwrap();
        assert!(open(&alias, Path::new("/fixture/wtn")).is_err());
        assert!(dir.command().is_err());
    }
}
