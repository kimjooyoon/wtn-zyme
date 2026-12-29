use std::{
    io::{self, Error, ErrorKind},
    os::unix::process::ExitStatusExt,
    process::{Child, ExitStatus},
};

pub(super) const UNIT: u64 = if cfg!(target_os = "macos") { 1 } else { 1024 };
pub(super) const SNAPSHOTS: [&str; 3] = ["71", "73", "75"];

pub(crate) fn collect(
    id: u32,
    mut reap: impl FnMut(libc::pid_t, &mut libc::c_int, &mut libc::rusage) -> io::Result<libc::pid_t>,
) -> io::Result<(ExitStatus, u64)> {
    let pid = libc::pid_t::try_from(id)
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "child_pid"))?;
    loop {
        let mut status = 0;
        let mut usage = unsafe { std::mem::zeroed::<libc::rusage>() };
        match reap(pid, &mut status, &mut usage) {
            Err(e) if e.raw_os_error() == Some(libc::EINTR) => continue,
            Err(e) => return Err(e),
            Ok(actual) if actual != pid => {
                return Err(Error::new(ErrorKind::InvalidData, "reaped_pid"));
            }
            Ok(_) => {}
        }
        let peak = u64::try_from(usage.ru_maxrss)
            .ok()
            .filter(|&n| n > 0)
            .and_then(|n| n.checked_mul(UNIT))
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "peak_rss"))?;
        return Ok((ExitStatus::from_raw(status), peak));
    }
}

pub(super) fn wait(child: &mut Child) -> io::Result<(ExitStatus, u64)> {
    collect(child.id(), |pid, status, usage| {
        let reaped = unsafe { libc::wait4(pid, status, 0, usage) };
        if reaped == -1 {
            Err(Error::last_os_error())
        } else {
            Ok(reaped)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        env,
        process::{Command, Stdio},
    };

    #[test]
    fn successful_and_failed_children() -> io::Result<()> {
        const MARK: &str = "ZYME_METER_CHILD_EXIT";
        match env::var(MARK).as_deref() {
            Ok("failed") => std::process::exit(7),
            Ok("success") => std::process::exit(0),
            _ => {}
        }
        let (_, module) = module_path!()
            .split_once("::")
            .ok_or(ErrorKind::InvalidInput)?;
        let test = format!("{module}::successful_and_failed_children");
        for (marker, code) in [("failed", 7), ("success", 0)] {
            let mut child = Command::new(env::current_exe()?)
                .env_clear()
                .env(MARK, marker)
                .args(["--exact", &test, "--test-threads=1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let (status, bytes) = wait(&mut child)?;
            assert_eq!(status.code(), Some(code));
            assert!(bytes > 0);
        }
        Ok(())
    }

    #[test]
    fn a_failed_child_cannot_supply_the_next_measurement() -> io::Result<()> {
        let (failed, peak) = collect(11, |pid, status, usage| {
            assert_eq!(pid, 11);
            *status = 7 << 8;
            usage.ru_maxrss = 317;
            Ok(pid)
        })?;
        assert_eq!((failed.code(), peak), (Some(7), 317 * UNIT));
        let mut attempts = 0;
        let (success, peak) = collect(12, |pid, status, usage| {
            assert_eq!(pid, 12);
            attempts += 1;
            if attempts == 1 {
                *status = 7 << 8;
                usage.ru_maxrss = 317;
                return Err(Error::from_raw_os_error(libc::EINTR));
            }
            assert_eq!((*status, usage.ru_maxrss), (0, 0));
            usage.ru_maxrss = 113;
            Ok(pid)
        })?;
        assert_eq!(attempts, 2);
        assert_eq!((success.code(), peak), (Some(0), 113 * UNIT));
        assert!(
            collect(13, |_, _, usage| {
                usage.ru_maxrss = 317;
                Ok(11)
            })
            .is_err()
        );
        assert!(collect(14, |pid, _, _| Ok(pid)).is_err());
        Ok(())
    }
}
