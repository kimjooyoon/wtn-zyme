use std::{
    io::{self, Read},
    mem::MaybeUninit,
    os::unix::process::ExitStatusExt,
    process::{Child, Command, ExitStatus, Output, Stdio},
};

fn wait(process: Child) -> (ExitStatus, u64) {
    let pid = libc::pid_t::try_from(process.id()).unwrap();
    assert!(pid > 0);
    let mut status = 0;
    let mut usage = MaybeUninit::<libc::rusage>::zeroed();
    loop {
        let result = unsafe { libc::wait4(pid, &mut status, 0, usage.as_mut_ptr()) };
        if result == pid {
            break;
        }
        assert_eq!(result, -1);
        assert_eq!(
            io::Error::last_os_error().kind(),
            io::ErrorKind::Interrupted
        );
    }
    let usage = unsafe { usage.assume_init() };
    let scale = if cfg!(target_os = "macos") { 1 } else { 1024 };
    let peak = u64::try_from(usage.ru_maxrss)
        .unwrap()
        .checked_mul(scale)
        .unwrap();
    (ExitStatus::from_raw(status), peak)
}

fn read(mut pipe: impl Read) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    pipe.read_to_end(&mut buf)?;
    Ok(buf)
}

pub(super) fn capture(command: &mut Command) -> (Output, u64) {
    let mut process = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let errors = process.stderr.take().unwrap();
    let worker = std::thread::spawn(move || read(errors));
    let out = read(process.stdout.take().unwrap());
    let (status, peak) = wait(process);
    let stderr = worker.join().unwrap().unwrap();
    (
        Output {
            status,
            stdout: out.unwrap(),
            stderr,
        },
        peak,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, io::Write};

    #[test]
    fn isolated() {
        const TEST: &str = "ZYME_RECEIVED_RSS_TEST";
        const SIZE: usize = 192 * 1024;
        if let Some(value) = env::var_os(TEST) {
            io::stderr().write_all(&vec![0x39; SIZE]).unwrap();
            io::stdout().write_all(&vec![0x30; SIZE]).unwrap();
            std::process::exit(value.to_str().unwrap().parse().unwrap());
        }
        for code in [7, 0] {
            let mut task = Command::new(env::current_exe().unwrap());
            task.env_clear().env(TEST, code.to_string()).args([
                "--exact",
                "meter::tests::isolated",
                "--nocapture",
            ]);
            let (result, peak) = capture(&mut task);
            assert_eq!(result.status.code(), Some(code));
            assert_eq!(result.stderr, vec![0x39; SIZE]);
            assert!(result.stdout.ends_with(&vec![0x30; SIZE]));
            assert!(peak > 0);
        }
    }
}
