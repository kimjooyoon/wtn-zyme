use super::Bytes;
include!("endpoint.rs");

fn git() -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-replace-objects")
        .env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

pub(super) fn verify_sources(g: &crate::Graph, files: &[(&str, &[u8])]) -> Result<()> {
    let rev = g.repos.get("wtn-zyme").ok_or("review_revision")?;
    require(crate::span::revision(rev), "review_revision")?;
    let mut request = String::new();
    let mut expected = Vec::new();
    for (path, bytes) in files {
        let f = g
            .files
            .get(&format!("wtn-zyme/{path}"))
            .ok_or("review_file")?;
        require(f.bytes == bytes.len(), "review_length")?;
        request.push_str(&format!("{rev}:{path}\n"));
        writeln!(expected, "{} blob {}", f.id, f.bytes)?;
        expected.extend_from_slice(bytes);
        expected.push(b'\n');
    }
    let raw = output(
        git().args(["cat-file", "--batch"]),
        request.as_bytes(),
        expected.len(),
    )?;
    require(raw == expected, "review_sources")
}

pub(super) fn refs() -> Result<[String; 2]> {
    let raw = output(
        git().args([
            "ls-remote",
            "--refs",
            "https://github.com/kimjooyoon/wtn-zyme.git",
            "refs/heads/main",
            "refs/heads/native/check",
        ]),
        b"",
        512,
    )?;
    let mut refs = [String::new(), String::new()];
    for line in std::str::from_utf8(&raw)?.lines() {
        let (sha, branch) = line.split_once("\trefs/heads/").ok_or("ref")?;
        let i = BRANCHES.iter().position(|s| *s == branch).ok_or("branch")?;
        require(
            refs[i].is_empty() && sha.len() == 40 && sha.bytes().all(|c| c.is_ascii_hexdigit()),
            "sha",
        )?;
        refs[i] = sha.to_owned();
    }
    require(refs.iter().all(|s| !s.is_empty()), "missing_branch")?;
    Ok(refs)
}

pub(super) fn ancestry(refs: &[String; 2]) -> Result<()> {
    require(
        git()
            .args(["merge-base", "--is-ancestor", &refs[0], &refs[1]])
            .stderr(Stdio::null())
            .status()?
            .success(),
        "ancestry",
    )
}

pub(super) fn files(sha: &str) -> Result<Bytes> {
    let mut paths = vec![
        "ci/source.json",
        "ci/bulk.json",
        "ci/vectors.jsonl",
        "ci/bundle.json",
        "ci/stream.json",
        "ci/resale.json",
        "ci/fixtures.json",
        "proof/ledger/resume.smt2",
        "proof/ledger/octets.smt2",
        "proof/ledger/recheck.smt2",
        "proof/ledger/usage.smt2",
        "proof/ledger/crash.smt2",
        "proof/ledger/spans.smt2",
        "proof/ledger/race.smt2",
        "proof/ledger/bundle.smt2",
        "proof/ledger/stream.smt2",
        "proof/ledger/Resale.smt2",
        "ci/ledger-pairs.sh",
    ];
    let optional = crate::native::duel::OPTIONAL_PROOFS.map(|(_, p)| p.0);
    paths.extend(optional);
    paths.extend(crate::native::duel::proof_files().map(|(key, _)| key));
    let request = paths
        .iter()
        .map(|p| format!("{sha}:{p}\n"))
        .collect::<String>();
    let raw = output(
        git().args(["cat-file", "--batch"]),
        request.as_bytes(),
        4 << 20,
    )?;
    let mut rest = raw.as_slice();
    let mut result = Bytes::new();
    for path in paths {
        let nl = rest.iter().position(|&c| c == b'\n').ok_or("git_record")?;
        let header = std::str::from_utf8(&rest[..nl])?;
        rest = &rest[nl + 1..];
        if (matches!(path, "ci/fixtures.json" | "ci/ledger-pairs.sh")
            || optional.contains(&path)
            || crate::native::duel::proof_files().any(|(k, _)| k == path))
            && header == format!("{sha}:{path} missing")
        {
            continue;
        }
        let (_, size) = header.split_once(" blob ").ok_or("blob")?;
        let n = size.parse::<usize>()?;
        require(rest.get(n) == Some(&b'\n'), "length")?;
        result.insert(path.to_string(), rest[..n].to_vec());
        rest = &rest[n + 1..];
    }
    require(rest.is_empty(), "trailing")?;
    Ok(result)
}

pub(super) fn status(runs: &[Run; 2]) -> Result<Value> {
    let [a, b] = runs;
    require(
        a.sha != b.sha && (a.id == 0 || b.id == 0 || (a.id != b.id && a.repo == b.repo)),
        "identity",
    )?;
    let mut next = json!(["wtn-zyme-source", 12, a.id, b.id]);
    let mut hold = Vec::new();
    let mut rows = Vec::new();
    for r in runs {
        let branch = BRANCHES[r.lane];
        rows.push(json!([
            branch,
            r.sha,
            (r.id != 0).then_some(r.id),
            (r.attempt != 0).then_some(r.attempt),
            r.state
        ]));
        if r.state != "success" {
            if matches!(
                r.state.as_str(),
                "queued" | "in_progress" | "waiting" | "requested" | "pending" | "missing"
            ) {
                if hold.is_empty() {
                    next = json!(["wait"]);
                }
            } else {
                next = json!(["inspect", branch]);
            }
            hold.push(json!([branch, r.state]));
        }
    }
    Ok(
        json!({"v":1,"runs":rows,"hold":hold,"eligible":false,"dispatch":false,"authority":[],"next":next}),
    )
}
