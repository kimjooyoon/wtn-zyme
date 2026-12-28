use super::*;

impl Host {
    pub(super) fn lock(&self, writing: bool) -> R<(File, u64)> {
        self.guard(writing, u64::MAX)
    }

    pub(super) fn guard(&self, unsigned: bool, cap: u64) -> R<(File, u64)> {
        if identity(&self.file)? != self.identity {
            return Err((18, 0));
        }
        let guard = File::open(&self.file).map_err(|_| (11, 0))?;
        guard.lock_shared().map_err(|_| (11, 0))?;
        let meta = guard.metadata().map_err(|_| (11, 0))?;
        if (meta.dev(), meta.ino()) != self.identity {
            return Err((18, 0));
        }
        let size = meta.len();
        if size > cap {
            return Err((4, 0));
        }
        if size > 0 {
            let mut last = [0];
            guard
                .read_exact_at(&mut last, size - 1)
                .map_err(|_| (11, 0))?;
            if last[0] != b'\n' {
                return Err((10, 0));
            }
            if unsigned {
                for line in BufReader::new(&guard).lines() {
                    let line = line.map_err(|_| (10, 0))?;
                    if let Some(word) = line
                        .split_whitespace()
                        .next()
                        .filter(|w| !w.starts_with('#'))
                    {
                        if word == "key" {
                            return Err((18, 0));
                        }
                        break;
                    }
                }
            }
        }
        Ok((guard, size))
    }
}
