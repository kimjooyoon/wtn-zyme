use super::{SCOPE, write};
use std::{fs, path::Path};

pub(super) fn verify(bin: &Path, mode: u8, root: &Path, seed: &[u8]) -> crate::Result<usize> {
    if !matches!(mode, 70 | 72)
        || !seed.ends_with(b"\n")
        || !seed
            .split(|&b| b == b'\n')
            .any(|line| line == b"deposit a0 100")
    {
        return Err("bridge_control_fixture".into());
    }
    let file = root.join("market.deals");
    let unchanged = || -> crate::Result<()> {
        let meta = fs::symlink_metadata(&file)?;
        if !meta.is_file() || meta.len() != seed.len() as u64 || fs::read(&file)? != seed {
            return Err("bridge_control_mutation".into());
        }
        Ok(())
    };
    unchanged()?;
    let current = crate::hash(seed);
    let before = crate::hash(b"");
    let mut checks = 0;
    let mut reject = |revision: &str,
                      scope: &[u64; 10],
                      input: &[u8],
                      code: u8,
                      row: usize|
     -> crate::Result<()> {
        let response = write(bin, mode, root, revision, scope, input);
        unchanged()?;
        let (success, stdout, stderr) = response?;
        let expected = format!("[-1,{code},{row}]\n");
        if success || !stdout.is_empty() || stderr != expected.as_bytes() {
            return Err(format!("bridge_control_{mode}_{checks}").into());
        }
        checks += 1;
        Ok(())
    };

    let deposit = b"deposit a0 1\n";
    reject(&before, &SCOPE, deposit, 19, 0)?;
    let mut read_only = SCOPE;
    read_only[0] = 3;
    reject(&current, &read_only, deposit, 18, 0)?;
    let mut no_withdraw = SCOPE;
    no_withdraw[0] &= !(1 << 4);
    reject(
        &current,
        &no_withdraw,
        b"deposit a0 1\nwithdraw a0 1\n",
        18,
        1,
    )?;
    let mut one_row = SCOPE;
    one_row[9] = 1;
    reject(&current, &one_row, b"deposit a0 1\ndeposit a0 2\n", 18, 1)?;
    reject(&current, &SCOPE, b"deposit a0 1\ndeposit a01 2\n", 27, 1)?;
    reject(&current, &SCOPE, b"deposit a0 1\n\xff\n", 13, 0)?;
    reject(&current, &SCOPE, b"withdraw a0 99999\n", 7, 0)?;
    reject(
        &current,
        &SCOPE,
        b"deposit a0 1\nwithdraw a0 99999\ngrant a0 3\n",
        7,
        1,
    )?;

    for _ in 0..2 {
        reject(&before, &SCOPE, seed, 19, 0)?;
    }
    Ok(checks)
}
