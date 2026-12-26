use crate::{
    R,
    codec::{MAX, Program},
    stream::State,
};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::Read,
    os::unix::fs::MetadataExt,
};
use wtn_zyme::Kernel;

fn opened(path: &str) -> R<File> {
    let err = |_| (11, 0);
    let meta = fs::symlink_metadata(path).map_err(err)?;
    if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 || meta.len() > MAX as u64 {
        return Err((18, 0));
    }
    let file = File::open(path).map_err(err)?;
    file.lock_shared().map_err(err)?;
    let actual = file.metadata().map_err(err)?;
    if (meta.dev(), meta.ino(), meta.len()) != (actual.dev(), actual.ino(), actual.len()) {
        return Err((31, 0));
    }
    Ok(file)
}

pub struct Scope {
    needs: File,
    deals: File,
}

impl Scope {
    pub fn load() -> R<Self> {
        let err = |_| (11, 0);
        let root = env::current_dir().map_err(err)?;
        let tmp = env::temp_dir().canonicalize().map_err(err)?;
        if root.parent() != Some(&tmp)
            || root.metadata().map_err(err)?.mode() & 0o077 != 0
            || !root
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("zyme-projection-"))
            || fs::read_dir(root).map_err(err)?.count() != 2
        {
            return Err((18, 0));
        }
        Ok(Self {
            needs: opened("market.needs")?,
            deals: opened("market.deals")?,
        })
    }

    pub fn project(&mut self, program: &Program<'_>, kernel: &mut Kernel<'_>) -> R<Option<State>> {
        let mut buf = [0u8; 65536];
        let mut hash = Sha256::new();
        let err = |_| (11, 0);
        loop {
            let n = self.needs.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        if lines::to_hex(&hash.finalize_reset()) != program.needs {
            return Err((31, 0));
        }
        let mut state = (program.mode != 2).then(|| State::start(&program.calls));
        let mut pending = Vec::new();
        let mut bytes = 0;
        let mut last = None;
        loop {
            let n = self.deals.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            bytes += n;
            last = Some(buf[n - 1]);
            hash.update(&buf[..n]);
            if state.is_none() {
                continue;
            }
            for part in buf[..n].split_inclusive(|&b| b == b'\n') {
                if part.last() != Some(&b'\n') {
                    pending.extend_from_slice(part);
                    if pending.len() > 9216 {
                        state = None
                    }
                    break;
                }
                let line = if pending.is_empty() {
                    part
                } else {
                    pending.extend_from_slice(part);
                    &pending[..]
                };
                let ok = std::str::from_utf8(&line[..line.len() - 1])
                    .ok()
                    .and_then(|s| state.as_mut()?.event(kernel, s))
                    .is_some();
                pending.clear();
                if !ok {
                    state = None;
                    break;
                }
            }
        }
        if last.is_some_and(|ch| ch != b'\n')
            || bytes as u64 != self.deals.metadata().map_err(err)?.len()
            || lines::to_hex(&hash.finalize()) != program.deals
        {
            return Err((31, 0));
        }
        if state.is_none() && program.mode == 1 {
            return Err((26, 0));
        }
        Ok(state)
    }
}
