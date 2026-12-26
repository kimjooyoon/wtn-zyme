use crate::{Graph, Result};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
};

pub struct File {
    pub id: String,
    pub text: String,
    pub bytes: usize,
    pub lines: usize,
}

fn git(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root).arg("--no-replace-objects");
    c
}

fn read(root: &Path, args: &[&str]) -> Result<String> {
    let r = git(root).args(args).output()?;
    if !r.status.success() {
        return Err("git".into());
    }
    Ok(String::from_utf8(r.stdout)?)
}

pub fn code(key: &str) -> bool {
    matches!(
        key.rsplit('.').next(),
        Some(
            "rs" | "lean"
                | "sh"
                | "mjs"
                | "js"
                | "jq"
                | "antt"
                | "rt"
                | "smt2"
                | "tf"
                | "py"
                | "hcl"
                | "c"
                | "h"
        )
    )
}

pub fn tracked(key: &str) -> bool {
    code(key)
        || matches!(
            key.rsplit('.').next(),
            Some("toml" | "lock" | "json" | "yaml" | "yml" | "md" | "txt")
        )
}

pub fn name(root: &Path) -> Result<String> {
    if read(root, &["rev-parse", "--show-prefix"])? != "\n" {
        return Err("root".into());
    }
    let path = root.canonicalize()?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("repo")?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err("repo".into());
    }
    Ok(name.to_owned())
}

pub fn load(g: &mut Graph, root: &Path, staged: bool, revision: &str) -> Result<()> {
    let repo = name(root)?;
    let rev = read(root, &["rev-parse", "--verify", revision])?
        .trim()
        .to_owned();
    if g.repos.insert(repo.clone(), rev.clone()).is_some() {
        return Err("duplicate".into());
    }
    let index = if staged {
        read(root, &["ls-files", "--stage", "-z"])?
    } else {
        read(root, &["ls-tree", "-rz", &rev])?
    };
    let mut work = Vec::new();
    for row in index.split_terminator('\0') {
        let (fields, file) = row.split_once('\t').ok_or("path")?;
        if !tracked(file)
            && !matches!(
                file.rsplit('/').next(),
                Some("lean-toolchain" | ".gitignore")
            )
            && !file.ends_with(".in")
        {
            if file.starts_with("fixtures/") && (file.ends_with(".bin") || file.ends_with(".z")) {
                g.data.nodes.insert(format!("{repo}/{file}"));
            }
            continue;
        }
        let f: Vec<_> = fields.split_whitespace().collect();
        if f.len() != 3 || (staged && f[2] != "0") || !matches!(f[0], "100644" | "100755") {
            return Err("mode".into());
        }
        if file.len() > 384
            || file.contains(['#', '\n', '\r', '\t'])
            || file
                .split('/')
                .any(|p| matches!(p, "" | "." | ".." | ".git"))
        {
            return Err("path".into());
        }
        work.push((
            format!("{repo}/{file}"),
            f[if staged { 1 } else { 2 }].to_owned(),
        ));
    }
    let mut child = git(root)
        .arg("cat-file")
        .arg("--batch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("stdin")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("stdout")?);
    let list = work.iter().fold(String::new(), |s, (_, id)| s + id + "\n");
    let feed = thread::spawn(move || input.write_all(list.as_bytes()));
    let run = (|| -> Result<()> {
        let mut total = 0usize;
        for (key, id) in work {
            let mut line = String::new();
            output.read_line(&mut line)?;
            let n: usize = line
                .trim_end()
                .strip_prefix(&format!("{id} blob "))
                .ok_or("blob")?
                .parse()?;
            total = total.checked_add(n).ok_or("bytes")?;
            if n > 8 << 20 || total > 64 << 20 {
                return Err("bytes".into());
            }
            let mut bytes = vec![0u8; n + 1];
            output.read_exact(&mut bytes)?;
            if bytes.pop() != Some(b'\n') {
                return Err("frame".into());
            }
            let text = String::from_utf8(bytes)?;
            let lines = text.lines().count();
            if g.files
                .insert(
                    key,
                    File {
                        id,
                        text,
                        lines,
                        bytes: n,
                    },
                )
                .is_some()
            {
                return Err("duplicate".into());
            }
        }
        Ok(())
    })();
    drop(output);
    let sent = feed.join();
    let closed = child.wait()?;
    run?;
    sent.map_err(|_| "pipe")??;
    if !closed.success() {
        return Err("eof".into());
    }
    Ok(())
}
