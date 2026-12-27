use super::{SCOPE, launch, write};
use crate::{Result, hash};
use std::path::Path;

const LIMIT: usize = 65_536;
const ROW: &[u8] = b"grant a65535 1\n";

pub(super) fn boundaries(bin: &Path, mode: u8) -> Result<usize> {
    if !matches!(mode, 70 | 72) {
        return Err("boundary_mode".into());
    }
    let mut rejected = 0;
    let mut reject = |root: &Path,
                      revision: &str,
                      scope: &[u64; 10],
                      input: &[u8],
                      image: &[u8],
                      fault: (u8, usize)|
     -> Result<()> {
        let response = write(bin, mode, root, revision, scope, input);
        launch::image(root, image)?;
        let (success, out, err) = response?;
        let expected = format!("[-1,{},{}]\n", fault.0, fault.1);
        if success || !out.is_empty() || err != expected.as_bytes() {
            return Err(format!("boundary_reject_{mode}_{rejected}").into());
        }
        rejected += 1;
        Ok(())
    };

    let empty = launch::fresh(b"")?;
    let revision = hash(b"");
    let mut rows = ROW.repeat(LIMIT + 1);
    reject(&empty.0, &revision, &SCOPE, &rows, b"", (4, LIMIT))?;
    rows.truncate(ROW.len() * LIMIT);
    let mut fewer = SCOPE;
    fewer[9] = (LIMIT - 1) as u64;
    reject(&empty.0, &revision, &fewer, &rows, b"", (18, LIMIT - 1))?;
    rows.pop();
    reject(&empty.0, &revision, &SCOPE, &rows, b"", (13, 0))?;
    rows.truncate(ROW.len() * (LIMIT - 1));
    rows.extend_from_slice(b"grant a00 1\n");
    reject(&empty.0, &revision, &SCOPE, &rows, b"", (27, LIMIT - 1))?;

    let oversized = vec![b'x'; LIMIT * 49 + 1];
    reject(&empty.0, &revision, &SCOPE, &oversized, b"", (4, 0))?;
    for (input, row) in [
        (&b"grant a65536 1\n"[..], 0),
        (b"offer c65536 a65535 2\n", 0),
        (b"deposit a0 1 # extra\n", 0),
        (b"grant a0 1\n\n", 1),
        (b"grant a0 1\ndeposit a0 1000000001\n", 1),
    ] {
        reject(&empty.0, &revision, &SCOPE, input, b"", (27, row))?;
    }

    rows.truncate(ROW.len() * (LIMIT - 1));
    let full = launch::fresh(&rows)?;
    let before = hash(&rows);
    let last = format!("deposit a{} {}\n", u16::MAX, 1_000_000_000);
    rows.extend_from_slice(b"deposit a65535 1000000000\n");
    let response = write(bin, mode, &full.0, &before, &SCOPE, last.as_bytes());
    launch::image(&full.0, &rows)?;
    let (success, out, err) = response?;
    if !success || out != b"{\"added\":1}\n" || !err.is_empty() {
        return Err("boundary_ack".into());
    }
    reject(&full.0, &before, &SCOPE, last.as_bytes(), &rows, (19, 0))?;
    reject(&full.0, &hash(&rows), &SCOPE, ROW, &rows, (26, 0))?;
    Ok(rejected)
}
