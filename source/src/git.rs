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
            Some("toml" | "lock" | "json" | "jsonl" | "yaml" | "yml" | "md" | "txt")
        )
}

pub fn name(root: &Path) -> Result<String> {
    let info = read(
        root,
        &[
            "rev-parse",
            "--show-prefix",
            "--path-format=absolute",
            "--git-common-dir",
        ],
    )?;
    let common = info
        .strip_prefix('\n')
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| !s.contains(['\n', '\r']))
        .ok_or("root")?;
    let path = root.canonicalize()?;
    let owner = Path::new(common).parent().ok_or("owner")?;
    let linked =
        path.join(".git").is_file() && Path::new(common).ends_with(".git") && path != owner;
    let named = if linked
        && !read(
            root,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                "HEAD",
                "--",
                "spec/graph.json",
                "src/checks/graph.json",
            ],
        )?
        .is_empty()
    {
        owner
    } else {
        path.as_path()
    };
    let name = named.file_name().and_then(|n| n.to_str()).ok_or("repo")?;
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
    let owner_graph = root
        .join(".git")
        .is_file()
        .then(|| format!("{repo}/spec/graph.json"));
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
                Some("lean-toolchain" | ".gitignore" | "plan.needs")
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
            if owner_graph.as_ref() == Some(&key)
                && serde_json::from_str::<serde_json::Value>(&text)?["repo"] != repo
            {
                return Err("owner".into());
            }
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
#[test]
fn worktrees_bind_the_graph_owner_and_leave_unregistered_snapshots_separate() {
    let base = std::env::temp_dir().join(format!("zyme-checkout-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let repo = base.join("wtn");
    let task = base.join("mcp-task");
    let history = base.join("wtn-scale");
    std::fs::create_dir(&repo).unwrap();
    let run = |args: &[&str]| {
        let result = git(&repo)
            .args([
                "-c",
                "user.name=fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result.stderr);
    };
    run(&["init", "-q", "--template="]);
    run(&["commit", "-qm", "empty", "--allow-empty"]);
    run(&[
        "worktree",
        "add",
        "--detach",
        "-q",
        history.to_str().unwrap(),
        "HEAD",
    ]);
    std::fs::create_dir(repo.join("spec")).unwrap();
    let graph = |id: &str| {
        serde_json::json!({"repo":id,"nodes":[{"id":"balance","src":["lib.rs#fn read("]}]})
            .to_string()
    };
    std::fs::write(repo.join("spec/graph.json"), graph("wtn")).unwrap();
    std::fs::write(repo.join("lib.rs"), "fn read() {}").unwrap();
    run(&["add", "lib.rs", "spec/graph.json"]);
    run(&["commit", "-qm", "graph"]);
    run(&[
        "worktree",
        "add",
        "--detach",
        "-q",
        task.to_str().unwrap(),
        "HEAD",
    ]);
    let mut g = Graph::build(&[task.clone(), history], "0").unwrap();
    assert!(g.repos.contains_key("wtn-scale"));
    assert!(g.data.nodes.contains("wtn#balance"));
    assert!(g.data.faults.is_empty());
    assert!(Graph::build(&[repo.clone(), task.clone()], "0").is_err());
    g.compare(&task, "HEAD^").unwrap();
    assert!(g.changed.contains("wtn/lib.rs"));
    std::fs::write(task.join("spec/graph.json"), graph("other")).unwrap();
    assert!(
        git(&task)
            .args(["add", "spec/graph.json"])
            .status()
            .unwrap()
            .success()
    );
    assert!(Graph::build(std::slice::from_ref(&task), "0").is_ok());
    assert!(Graph::build(&[task], "1").is_err());
    std::fs::remove_dir_all(base).unwrap();
}
