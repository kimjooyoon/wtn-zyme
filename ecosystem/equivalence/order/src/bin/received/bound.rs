use super::{Fault, R, Scope, Store};
use std::{
    fs::{self, File, Metadata},
    io::{Error, ErrorKind},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const FDS: [i32; 2] = [8, 9];
const NAMES: [&str; 2] = ["market.needs", "market.deals"];
const MISMATCH: Fault = (31, 3);
const MISSING: Fault = (31, 4);
type Id = (u64, u64);

fn fault(e: Error) -> Fault {
    if e.kind() == ErrorKind::NotFound || e.raw_os_error() == Some(libc::EBADF) {
        MISSING
    } else {
        MISMATCH
    }
}

fn identity(m: Metadata) -> R<Id> {
    if !m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0 || m.len() > 1 << 24 {
        return Err(MISMATCH);
    }
    Ok((m.dev(), m.ino()))
}

fn source(path: &Path, id: Id) -> R<File> {
    if identity(path.symlink_metadata().map_err(fault)?)? != id {
        return Err(MISMATCH);
    }
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(fault)?;
    if identity(file.metadata().map_err(fault)?)? != id {
        return Err(MISMATCH);
    }
    Ok(file)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) len: u64,
    pub(super) modified: (i64, i64),
    changed: (i64, i64),
}

pub(super) struct Binding {
    root: PathBuf,
    files: [File; 2],
    ids: [Id; 2],
}

impl Binding {
    pub(super) fn inherited(root: PathBuf) -> R<Scope> {
        let paths = FDS.map(|fd| format!("/dev/fd/{fd}"));
        for path in &paths {
            if !fs::metadata(path).map_err(fault)?.is_file() {
                return Err(MISMATCH);
            }
        }
        let [a, b] = paths.map(|path| File::open(path).map_err(fault));
        Self::open(root, [a?, b?])
    }

    fn open(root: PathBuf, trusted: [File; 2]) -> R<Scope> {
        let [a, b] = trusted
            .each_ref()
            .map(|file| identity(file.metadata().map_err(fault)?));
        let ids = [a?, b?];
        if ids[0] == ids[1] {
            return Err(MISMATCH);
        }
        let files = [
            source(&root.join(NAMES[0]), ids[0])?,
            source(&root.join(NAMES[1]), ids[1])?,
        ];
        let [needs, deals] = files
            .each_ref()
            .map(|f| format!("/dev/fd/{}", f.as_raw_fd()));
        let keys = root.join("keys");
        let bound = Self { root, files, ids };
        bound.check()?;
        Ok(Scope {
            needs: Store::with_keys(&needs, keys.clone()).with_only_marks(),
            deals: Store::with_keys(&deals, keys).with_only_marks(),
            bound: Some(bound),
        })
    }

    pub(super) fn stamps(&self) -> R<[Stamp; 2]> {
        self.check()?;
        let [a, b] = self.files.each_ref().map(|f| {
            f.metadata()
                .map(|m| Stamp {
                    len: m.len(),
                    modified: (m.mtime(), m.mtime_nsec()),
                    changed: (m.ctime(), m.ctime_nsec()),
                })
                .map_err(fault)
        });
        Ok([a?, b?])
    }

    pub(super) fn release_reads(&self) -> R<()> {
        #[cfg(target_os = "macos")]
        for (i, file) in self.files.iter().enumerate() {
            file.unlock().map_err(|_| (11, i))?;
        }
        Ok(())
    }

    pub(super) fn records(&self) -> R<File> {
        source(&self.root.join(NAMES[1]), self.ids[1])
    }

    pub(super) fn check(&self) -> R<()> {
        for (i, name) in NAMES.iter().enumerate() {
            let meta = self.root.join(name).symlink_metadata().map_err(fault)?;
            if identity(meta)? != self.ids[i]
                || identity(self.files[i].metadata().map_err(fault)?)? != self.ids[i]
            {
                return Err(MISMATCH);
            }
        }
        if self.root.metadata().map_err(fault)?.mode() & 0o077 != 0
            || fs::read_dir(&self.root).map_err(fault)?.count() != 2
        {
            return Err((18, 0));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, io::Write, os::unix::fs::DirBuilderExt};

    #[test]
    fn contract() {
        use serde_json::{Value, json};
        let spec: Value =
            serde_json::from_slice(include_bytes!("../../../received.bound.json")).unwrap();
        assert_eq!(spec["wire"][1], deals::hash(super::super::inspect::SPEC));
        assert_eq!(spec["fds"], json!([[FDS[0], NAMES[0]], [FDS[1], NAMES[1]]]));
        for (entry, (code, index)) in spec["faults"]
            .as_array()
            .unwrap()
            .iter()
            .zip([MISMATCH, MISSING])
        {
            assert_eq!(entry[1], json!([-1, code, index]));
        }
    }

    #[test]
    fn original_only() {
        let root = env::temp_dir().join(format!("zyme-received-bound-{}", std::process::id()));
        let saved = root.with_extension("saved");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::DirBuilder::new().mode(0o700).create(&saved).unwrap();
        let data = [
            b"complaint tax by mina \"Read Tax\"\n".as_slice(),
            b"deposit pool 300\n".as_slice(),
        ];
        let write = |i: usize, src: &[u8]| {
            File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(root.join(NAMES[i]))
                .unwrap()
                .write_all(src)
                .unwrap();
        };
        for (i, src) in data.iter().enumerate() {
            write(i, src);
        }
        let pins = data.map(deals::hash);
        let open = || NAMES.map(|name| File::open(root.join(name)).unwrap());
        let trusted = open();
        let mut scope = Binding::open(root.clone(), open()).unwrap();
        for (i, name) in NAMES.iter().enumerate() {
            let here = root.join(name);
            let other = saved.join(name);
            let hide = || fs::rename(&here, &other).unwrap();
            let show = || fs::rename(&other, &here).unwrap();
            let lost = scope.paired(&pins, |_, _| {
                hide();
                Ok([1u64; 2])
            });
            assert_eq!(lost, Err(MISSING));
            write(i, data[i]);
            assert_eq!(scope.paired(&pins, |_, _| Ok(())), Err(MISMATCH));
            let keys = trusted.each_ref().map(|f| f.try_clone().unwrap());
            assert_eq!(Binding::open(root.clone(), keys).err(), Some(MISMATCH));
            show();
            let replace = scope.paired(&pins, |_, _| {
                hide();
                write(i, data[i]);
                Ok([1u64; 2])
            });
            assert_eq!(replace, Err(MISMATCH));
            show();
            hide();
            write(i, b"");
            let id = if i == 0 {
                scope.needs.read_versioned().unwrap().1
            } else {
                scope.deals.read_versioned().unwrap().1
            };
            assert_eq!(id, pins[i]);
            show();
            scope.paired(&pins, |_, _| Ok(())).unwrap();
        }
        drop(scope);
        drop(trusted);
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir(saved).unwrap();
    }
}
