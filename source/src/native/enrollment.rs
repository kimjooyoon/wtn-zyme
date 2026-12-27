use super::Session;
use crate::{Result, Value, hash, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn private(parent: &Path, name: &str) -> Result<PathBuf> {
    let path = parent.join(name);
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok(path)
}

fn command(bin: &Path, home: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("HOME", home)
        .env("TMPDIR", home)
        .env("ZYME_QUEUE_ROOT", home.join("state"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn invoke(cmd: &mut Command, input: &[u8]) -> Result<Vec<u8>> {
    let mut child = cmd.spawn()?;
    let write = child
        .stdin
        .take()
        .ok_or("enrollment_stdin")?
        .write_all(input);
    let out = child.wait_with_output()?;
    write?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err("enrollment_process".into());
    }
    Ok(out.stdout)
}

fn suites(bin: &Path, home: &Path) -> Result<Vec<String>> {
    let reply = invoke(command(bin, home).arg("0"), b"[62]\n")?;
    let schema: Value = serde_json::from_slice(&reply)?;
    let class = &schema[1]["classes"][0];
    if schema[0] != 62 || class[0] != 1 || class[1] != "cargo_test" {
        return Err("enrollment_class".into());
    }
    let names: Vec<String> = serde_json::from_value(class[2].clone())?;
    let mut expected = BTreeSet::new();
    for item in fs::read_dir("tests")? {
        let item = item?;
        let filename = item
            .file_name()
            .into_string()
            .map_err(|_| "enrollment_filename")?;
        if let Some(name) = filename.strip_suffix(".rs")
            && !filename.starts_with('.')
        {
            if !item.file_type()?.is_file() {
                return Err("enrollment_test_file".into());
            }
            expected.insert(name.to_owned());
        }
    }
    if !(1..=128).contains(&names.len())
        || !expected.contains("checks")
        || expected.len() != names.len()
        || !names.iter().all(|name| expected.remove(name))
    {
        return Err("enrollment_suites".into());
    }
    Ok(names)
}

struct Plan {
    puts: Vec<Vec<u8>>,
    args: [String; 5],
    next: Vec<u8>,
    ticket: String,
    pending: Vec<u8>,
}

fn line(value: &Value) -> Result<Vec<u8>> {
    let mut row = serde_json::to_vec(value)?;
    row.push(b'\n');
    Ok(row)
}

impl Plan {
    fn new(names: &[String]) -> Result<Self> {
        let rev = "a".repeat(40);
        let lock = "b".repeat(64);
        let host = "c".repeat(64);
        let pins = [&lock, &host];
        let mut puts = Vec::with_capacity(names.len());
        let mut tickets = Vec::with_capacity(names.len());
        for (i, name) in names.iter().enumerate() {
            let priority = if name == "checks" { 2 } else { 1 };
            puts.push(line(&json!(["put", priority, 1, rev, pins, [i]]))?);
            tickets.push(json!([i + 1, priority, 1, rev, pins, [i]]));
        }
        let targets: Vec<_> = (0..names.len()).collect();
        let mut order = targets.clone();
        order.sort_unstable_by_key(|&i| (names[i] != "checks", i));
        let links: Vec<_> = order.into_iter().map(|i| json!([i + 1, [i]])).collect();
        let payload = json!([1, rev, pins, targets, links]);
        let ticket = hash(&serde_json::to_vec(&payload)?);
        let next = line(&json!([[62, ticket, payload]]))?;
        let pending = serde_json::to_vec(&json!([names.len() + 1, tickets, null, [], []]))?;
        Ok(Self {
            puts,
            args: ["18".into(), "1".into(), rev, lock, host],
            next,
            ticket,
            pending,
        })
    }

    fn measure(&self, bin: &Path, home: &Path, bulk: bool) -> Result<(u64, Vec<u8>)> {
        let mut cmd = command(bin, home);
        if bulk {
            cmd.args(&self.args);
        } else {
            cmd.arg("18").stdout(Stdio::null());
        }
        let start = Instant::now();
        let stdout = if bulk {
            invoke(&mut cmd, b"")?
        } else {
            for put in &self.puts {
                invoke(&mut cmd, put)?;
            }
            invoke(cmd.stdout(Stdio::piped()), b"[\"next\"]\n")?
        };
        let ns = u64::try_from(start.elapsed().as_nanos())?;
        if ns == 0 {
            return Err("enrollment_clock".into());
        }
        Ok((ns, stdout))
    }

    fn verify(&self, homes: &[PathBuf; 2], stdout: &[Vec<u8>; 2]) -> Result<()> {
        let raw = stdout[1].strip_suffix(b"\n").unwrap_or(&stdout[1]);
        if stdout[0] != self.next || raw != self.ticket.as_bytes() {
            return Err("enrollment_ticket".into());
        }
        for home in homes {
            let root = home.join("state");
            if !root.symlink_metadata()?.is_dir() {
                return Err("enrollment_state".into());
            }
            let path = root.join("pending");
            let metadata = path.symlink_metadata()?;
            if !metadata.is_file()
                || metadata.len() != self.pending.len() as u64
                || fs::read(path)? != self.pending
            {
                return Err("enrollment_snapshot".into());
            }
        }
        Ok(())
    }
}

fn summarize(samples: &mut [u64]) -> Result<(u64, u64)> {
    let n = samples.len();
    if n == 0 {
        return Err("enrollment_empty".into());
    }
    let total = samples
        .iter()
        .try_fold(0u64, |sum, &ns| sum.checked_add(ns))
        .ok_or("enrollment_total")?;
    samples.sort_unstable();
    Ok((total, samples[(n - 1) / 2].midpoint(samples[n / 2])))
}

fn identity(bin: &Path) -> Result<(u64, u64, u64, SystemTime)> {
    let m = bin.metadata()?;
    Ok((m.dev(), m.ino(), m.len(), m.modified()?))
}

pub(super) fn compare(bin: &Path, repeats: usize) -> Result<Value> {
    if !(1..=31).contains(&repeats) {
        return Err("enrollment_pairs".into());
    }
    let bin = bin.canonicalize()?;
    let built = identity(&bin)?;
    let temp = std::env::temp_dir().canonicalize()?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let session = Session(private(
        &temp,
        &format!("zyme-enrollment-{}-{nonce}", std::process::id()),
    )?);
    let names = suites(&bin, &private(&session.0, "schema")?)?;
    let plan = Plan::new(&names)?;
    let mut samples = [Vec::with_capacity(repeats), Vec::with_capacity(repeats)];
    for pair in 0..repeats {
        let homes = [
            private(&session.0, &format!("{pair}-puts"))?,
            private(&session.0, &format!("{pair}-batch"))?,
        ];
        let mut outputs = [Vec::new(), Vec::new()];
        let mut times = [0; 2];
        for arm in [pair % 2, 1 - pair % 2] {
            let (ns, out) = plan.measure(&bin, &homes[arm], arm == 1)?;
            times[arm] = ns;
            outputs[arm] = out;
        }
        plan.verify(&homes, &outputs)?;
        if identity(&bin)? != built {
            return Err("enrollment_binary_changed".into());
        }
        samples[0].push(times[0]);
        samples[1].push(times[1]);
    }
    let (before, old_median) = summarize(&mut samples[0])?;
    let (after, new_median) = summarize(&mut samples[1])?;
    let target = (repeats >= 3).then_some(u128::from(before) >= 3 * u128::from(after));
    Ok(json!({
        "v":1,"scope":"synthetic_queue_enrollment","arms":["put_next","batch"],
        "pairs":repeats,"suites":names.len(),"processes_per_pair":[names.len()+1,1],
        "elapsed_ns":[before,after],"median_ns":[old_median,new_median],"verified_equal":samples[0].len(),
        "at_least_3x":target,"full_ci":false,"promote":false,"dispatch":false,"authority":[]
    }))
}

#[test]
fn priority_changes_links_without_reordering_pending_tickets() {
    let plan = Plan::new(&["first".into(), "checks".into(), "last".into()]).unwrap();
    let next: Value = serde_json::from_slice(&plan.next).unwrap();
    let queue: Value = serde_json::from_slice(&plan.pending).unwrap();
    let rev = "a".repeat(40);
    let pins = ["b".repeat(64), "c".repeat(64)];
    let payload = json!([1, rev, pins, [0, 1, 2], [[2, [1]], [1, [0]], [3, [2]]]]);
    assert_eq!(
        next,
        json!([[62, hash(&serde_json::to_vec(&payload).unwrap()), payload]])
    );
    assert_eq!(
        queue,
        json!([
            4,
            [
                [1, 1, 1, rev, pins, [0]],
                [2, 2, 1, rev, pins, [1]],
                [3, 1, 1, rev, pins, [2]]
            ],
            null,
            [],
            []
        ])
    );
}

#[test]
fn checked_elapsed_totals_and_even_median() {
    assert_eq!(summarize(&mut [4, 8, 2]).unwrap(), (14, 4));
    assert_eq!(summarize(&mut [7, 11, 1, 3]).unwrap(), (22, 5));
    assert!(summarize(&mut []).is_err());
    assert!(summarize(&mut [u64::MAX, 1]).is_err());
}
