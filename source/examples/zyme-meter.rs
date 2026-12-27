#[path = "../src/native/duel/meter.rs"]
mod meter;

use std::{
    env,
    io::{self, Write},
    path::Path,
    process::Command,
    time::Instant,
};

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let mut cmd = match args.as_slice() {
        [load] if load == "2" || load == "18" => {
            let n = if load == "2" { 2 } else { 18 };
            let mut bytes = vec![0u8; n << 20];
            for page in bytes.chunks_mut(4096) {
                page[0] = 1;
            }
            std::hint::black_box(&bytes);
            return Ok(());
        }
        [op, load] if op == "0" && (load == "2" || load == "18") => {
            let mut c = Command::new(env::current_exe()?);
            c.arg(load);
            c
        }
        [bin, params @ ..] if Path::new(bin).is_absolute() => {
            let root = env::current_dir()?;
            let valid = match params {
                [dir, cmd, tail] if dir == root.as_os_str() => {
                    (cmd == "add" || cmd == "snapshot") && tail == "-"
                }
                [op, dir] if dir == root.as_os_str() => {
                    op.to_str().is_some_and(|s| meter::SNAPSHOTS.contains(&s))
                }
                [op, dir, _, scope @ ..] if dir == root.as_os_str() => {
                    (op == "70" || op == "72") && scope.len() == 10
                }
                _ => false,
            };
            if !valid {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let mut c = Command::new(bin);
            c.args(params);
            c
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    let (status, peak) = meter::wait(&mut child)?;
    let elapsed =
        u64::try_from(start.elapsed().as_nanos()).map_err(|_| io::ErrorKind::InvalidData)?;
    if !status.success() || elapsed == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    io::stderr().write_all(&[elapsed.to_le_bytes(), peak.to_le_bytes()].concat())
}
