use super::*;
use std::os::unix::fs::DirEntryExt;

const ENTRIES: usize = 1 << 18;
const ROWS: usize = 3 + 2 * PARTS.len();
const RECENT: u64 = 1;
const BUSY: u64 = 2;
const IDLE: u64 = 3;
const UNSAFE: u64 = 5;
const UNKNOWN: u64 = 6;

#[derive(Default, Clone, Copy)]
struct Usage {
    files: u64,
    bytes: u64,
}

impl Usage {
    fn add(&mut self, other: Self) -> io::Result<()> {
        self.files = self
            .files
            .checked_add(other.files)
            .ok_or(ErrorKind::InvalidData)?;
        self.bytes = self
            .bytes
            .checked_add(other.bytes)
            .ok_or(ErrorKind::InvalidData)?;
        Ok(())
    }

    fn file(&mut self, m: &Metadata) -> io::Result<()> {
        let bytes = if m.nlink() == 1 {
            m.blocks().checked_mul(512).ok_or(ErrorKind::InvalidData)?
        } else {
            0
        };
        self.add(Self { files: 1, bytes })
    }

    fn row(self, state: u64) -> [u64; 3] {
        [state, self.files, self.bytes]
    }
}

#[derive(Default)]
struct Part {
    state: u64,
    inode: u64,
    generated: Usage,
    other: Usage,
}

#[derive(Default)]
pub(super) struct Profile {
    state: u64,
    locks: Vec<File>,
    total: Usage,
    eligible: Usage,
    root: Usage,
    parts: [Part; PARTS.len()],
}

impl Profile {
    pub(super) fn decision(&self) -> [u64; 3] {
        self.eligible.row(self.state)
    }

    fn rows(&self) -> [[u64; 3]; ROWS] {
        let mut rows = [[0; 3]; ROWS];
        rows[0] = self.total.row(self.state);
        rows[1] = self.eligible.row(IDLE);
        rows[2] = self.root.row(UNKNOWN);
        for (i, part) in self.parts.iter().enumerate() {
            rows[3 + i * 2] = part.generated.row(part.state);
            rows[4 + i * 2] = part.other.row(UNKNOWN);
        }
        rows
    }

    fn unavailable(err: io::Error) -> Self {
        let state = match err.kind() {
            ErrorKind::WouldBlock => BUSY,
            ErrorKind::FileTooLarge => UNKNOWN,
            _ => UNSAFE,
        };
        let mut p = Self {
            state,
            ..Self::default()
        };
        for part in &mut p.parts {
            part.state = state;
        }
        p
    }
}

enum Purpose {
    Sweep,
    Report(usize),
}

struct Walk {
    device: u64,
    now: SystemTime,
    purpose: Purpose,
}

impl Walk {
    fn reporting(&self) -> bool {
        matches!(self.purpose, Purpose::Report(_))
    }

    fn step(&mut self) -> io::Result<()> {
        if let Purpose::Report(n) = &mut self.purpose {
            *n = n.checked_sub(1).ok_or(ErrorKind::FileTooLarge)?;
        }
        Ok(())
    }

    fn visit(
        &mut self,
        entry: fs::DirEntry,
        depth: u8,
        generated: bool,
        usage: &mut Usage,
    ) -> io::Result<bool> {
        require(depth <= 48)?;
        let m = entry.metadata()?;
        if m.dev() != self.device
            || !(m.is_dir() || m.is_file())
            || self.reporting() && entry.ino() != m.ino()
        {
            require(!generated)?;
            return Ok(true);
        }
        let mut idle = !generated || cold(&m, self.now)?;
        if !idle && !self.reporting() {
            return Ok(false);
        }
        if m.is_dir() {
            for child in self.entries(&entry.path(), &m)? {
                self.step()?;
                idle &= self.visit(child?, depth + 1, generated, usage)?;
                if !idle && !self.reporting() {
                    break;
                }
            }
        } else {
            usage.file(&m)?;
        }
        Ok(idle)
    }

    fn entries(&self, path: &Path, dir: &Metadata) -> io::Result<fs::ReadDir> {
        let entries = path.read_dir()?;
        if self.reporting() {
            let current = path.symlink_metadata()?;
            require(
                current.is_dir() && (current.dev(), current.ino()) == (self.device, dir.ino()),
            )?;
        }
        Ok(entries)
    }

    fn part(&mut self, path: &Path, name: &str) -> io::Result<Part> {
        let folder = path.join(name);
        let dir = match folder.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Part::default()),
            other => other?,
        };
        require(dir.is_dir() && dir.dev() == self.device && dir.mode() & 0o022 == 0)?;
        let mut part = Part {
            inode: dir.ino(),
            ..Part::default()
        };
        let mut idle = cold(&dir, self.now)?;
        if idle || self.reporting() {
            for entry in self.entries(&folder, &dir)? {
                self.step()?;
                let entry = entry?;
                if generated(name, &entry.file_name().to_string_lossy()) {
                    require(entry.file_type()?.is_file() == matches!(name, "deps" | "examples"))?;
                    idle &= self.visit(entry, 1, true, &mut part.generated)?;
                    if !idle && !self.reporting() {
                        break;
                    }
                } else if self.reporting() {
                    self.visit(entry, 1, false, &mut part.other)?;
                }
            }
        }
        part.state = if idle { IDLE } else { RECENT };
        Ok(part)
    }
}

fn inspect(path: &Path, device: u64, now: SystemTime, purpose: Purpose) -> io::Result<Profile> {
    let dir = match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Profile::default()),
        other => other?,
    };
    require(dir.is_dir() && dir.dev() == device && dir.mode() & 0o022 == 0)?;
    let mut walk = Walk {
        device,
        now,
        purpose,
    };
    let mut p = Profile::default();
    for name in LOCKS {
        p.locks
            .push(guard(&path.join(name), device, !walk.reporting())?);
    }
    let mut idle = cold(&dir, now)?;
    for file in &p.locks {
        idle = idle && cold(&file.metadata()?, now)?;
    }
    let mut generated = Usage::default();
    for (part, name) in p.parts.iter_mut().zip(PARTS) {
        if !idle && !walk.reporting() {
            break;
        }
        *part = walk.part(path, name)?;
        idle &= part.state != RECENT;
        generated.add(part.generated)?;
        p.total.add(part.other)?;
    }
    p.state = if idle { IDLE } else { RECENT };
    if idle {
        p.eligible = generated;
    }
    p.total.add(generated)?;
    if walk.reporting() {
        for entry in walk.entries(path, &dir)? {
            walk.step()?;
            let entry = entry?;
            if p.parts
                .iter()
                .any(|part| part.state != 0 && part.inode == entry.ino())
            {
                continue;
            }
            walk.visit(entry, 1, false, &mut p.root)?;
        }
        p.total.add(p.root)?;
    }
    Ok(p)
}

pub(super) fn candidates(path: &Path, device: u64, now: SystemTime) -> io::Result<Profile> {
    inspect(path, device, now, Purpose::Sweep)
}

pub(super) fn report(base: &Path, device: u64, now: SystemTime, live: bool) -> Vec<[u64; 3]> {
    let mut rows = Vec::with_capacity(1 + ROWS * PROFILES.len());
    rows.push([21, TTL, u64::from(live)]);
    for name in PROFILES {
        let path = base.join("target").join(name);
        let profile = inspect(&path, device, now, Purpose::Report(ENTRIES))
            .unwrap_or_else(Profile::unavailable);
        rows.extend(profile.rows());
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_limit_discards_partial_totals_and_releases_every_guard() {
        let t = super::super::tests::make("limit");
        let path = t.0.join("target/debug");
        let device = path.symlink_metadata().unwrap().dev();
        let now = SystemTime::now() + Duration::from_secs(TTL + 5);
        let read = |device, limit| {
            inspect(&path, device, now, Purpose::Report(limit))
                .unwrap_or_else(Profile::unavailable)
                .rows()
        };
        for n in 0..7 {
            let rows = read(device, n);
            assert_eq!(rows[0], [UNKNOWN, 0, 0]);
            assert!(rows.iter().all(|row| row[1..] == [0, 0]));
        }
        assert_eq!(read(device, 7)[1][..2], [IDLE, 1]);
        assert_eq!(read(device ^ 1, ENTRIES)[0], [UNSAFE, 0, 0]);
    }

    #[test]
    fn allocation_overflow_is_never_a_deletion_estimate() {
        let mut total = Usage {
            files: 1,
            bytes: u64::MAX - 511,
        };
        let err = total
            .add(Usage {
                files: 1,
                bytes: 512,
            })
            .unwrap_err();
        let rows = Profile::unavailable(err).rows();
        assert_eq!(rows[0], [UNSAFE, 0, 0]);
        assert_eq!(rows[1], [IDLE, 0, 0]);
    }
}
