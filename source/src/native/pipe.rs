use crate::Result;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
};

pub(super) fn receive(mut stream: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream.by_ref().take(limit as u64).read_to_end(&mut bytes)?;
    if bytes.len() == limit && stream.read(&mut [0])? != 0 {
        return Err("output_limit".into());
    }
    Ok(bytes)
}

pub(super) fn exchange(
    cmd: &mut Command,
    input: &[u8],
    limit: usize,
    failure: &'static str,
) -> Result<Vec<u8>> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(failure.into());
    };
    thread::scope(|scope| {
        let errors = scope.spawn(move || stderr.read(&mut [0_u8; 1]));
        let writer = scope.spawn(move || stdin.write_all(input));
        let received = receive(stdout, limit);
        if received.is_err() {
            let _ = child.kill();
        }
        let status = child.wait();
        let sent = writer.join().map_err(|_| failure)?;
        let error = errors.join().map_err(|_| failure)?;
        let bytes = received?;
        if !status?.success() || error? != 0 {
            return Err(failure.into());
        }
        sent?;
        Ok(bytes)
    })
}

#[test]
fn exact_output_boundary_never_reads_the_unbounded_tail() {
    for n in [0, 1, 8192, 8193] {
        let bytes = vec![0u8; n];
        assert_eq!(receive(bytes.as_slice(), n).unwrap(), bytes);
        let mut endless = std::io::repeat(42).take(u64::MAX);
        assert!(receive(&mut endless, n).is_err());
        assert_eq!(endless.limit(), u64::MAX - n as u64 - 1);
    }
}
