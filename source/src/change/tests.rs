use super::*;
use std::{fs, path::PathBuf, process::Command};

struct Repo(PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_at(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "--no-replace-objects",
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
fn complete_push_includes_first_deletion_and_checks_even_if_tip_looks_small() -> Result<()> {
    let temp = env::temp_dir().join(format!("zyme-push-{}", std::process::id()));
    fs::create_dir(&temp)?;
    let owned = Repo(temp);
    let dir = owned.0.join("wtn-zyme");
    fs::create_dir(&dir)?;
    let run = |args: &[&str]| git_at(&dir, args);
    let commit = |name: &str| {
        run(&["add", "-A"]);
        run(&["commit", "-qm", name]);
        run(&["rev-parse", "HEAD"])
    };
    run(&["init", "-q", "--template=", "--object-format=sha1"]);
    fs::create_dir_all(dir.join("src/actions"))?;
    fs::write(dir.join("src/actions/span.rs"), "fn select(){}\n")?;
    fs::write(dir.join("removed.rs"), "fn test(){}\n")?;
    let a = commit("base");
    fs::remove_file(dir.join("removed.rs"))?;
    fs::write(dir.join("first.rs"), "fn first(){}\n")?;
    let b = commit("first");
    fs::write(dir.join("last.rs"), "fn last(){}\n")?;
    let c = commit("second");
    let mut g = Graph::default();
    git::load(&mut g, &dir, false, "HEAD")?;
    g.compare_push(&dir, Some(&a))?;
    let proof = g.push.as_ref().unwrap();
    assert_eq!(proof[0], json!([[c, b], [b, a]]));
    let seal = validate(proof, &c).unwrap();
    let mut agent = wtn_zyme::Agent::open(None).unwrap();
    assert_eq!(
        seal,
        agent.request(&json!([55, 8, [a, c], proof[0]])).unwrap()
    );
    let v = g.report();
    assert_eq!(binding(&v)?, Some(seal.clone()));
    assert_eq!(
        v["before"],
        json!({"wtn-zyme/first.rs":0,"wtn-zyme/removed.rs":1,"wtn-zyme/last.rs":0})
    );
    let restore = |v: &Value| {
        let data = serde_json::to_vec(v).unwrap();
        crate::replay::decode(&data, &crate::hash(&data))
    };
    let restored = restore(&v)?;
    let mut other = Graph::default();
    git::load(&mut other, &dir, false, "HEAD")?;
    other.compare_push(&dir, Some(&b))?;
    let left = dir.join("left.62");
    let right = dir.join("right.62");
    let save = |path: &Path, doc: &Value| -> Result<String> {
        let bytes = serde_json::to_vec(doc)?;
        fs::write(path, &bytes)?;
        Ok(crate::hash(&bytes))
    };
    let original = save(&left, &v)?;
    let different = save(&right, &other.report())?;
    let pair = |pin: &str| {
        alignment(&[
            left.display().to_string(),
            original.clone(),
            right.display().to_string(),
            pin.into(),
        ])
    };
    let (aligned, change) = pair(&different)?;
    assert!(!aligned);
    assert_eq!(change["class"], "push_range");
    assert_eq!(change["base_depth_files"], json!([[a, 2, 3], [b, 1, 1]]));
    assert_eq!(change["authority"], json!([]));
    assert!(pair(&original).is_err());
    let mut revised = other.report();
    revised["epoch"] = json!("different");
    assert_eq!(pair(&save(&right, &revised)?)?.1["class"], "graph_content");
    let mut bytes = serde_json::to_vec(&v)?;
    bytes.push(b'\n');
    fs::write(&right, &bytes)?;
    assert_eq!(pair(&crate::hash(&bytes))?.1["class"], "encoding");
    let (matched, out) = pair(&save(&right, &v)?)?;
    assert!(matched);
    assert_eq!(out["class"], "same_graph");
    assert_eq!(out["eligible"], false);
    assert_eq!(out["next"], json!([12, 8]));
    assert!(alignment(&[a.clone(), a.clone()])?.0);
    assert!(!alignment(&[a.clone(), b.clone()])?.0);
    assert!(alignment(&[a.clone(), "0".repeat(40)]).is_err());
    fs::remove_file(&left)?;
    fs::remove_file(&right)?;
    assert_eq!(restored.work_rows(&json!("push_range")).unwrap()[0], seal);
    assert_eq!(
        restored.work_rows(&json!(["push_range", 1])).unwrap()[0][2],
        json!([b, a])
    );
    assert!(restored.work_rows(&json!(["push_range", 2])).is_none());
    for p in [
        "/push/0/0/0",
        "/push/0/1/1",
        "/push/1/4",
        "/push/1/5",
        "/push/1/6",
        "/repo/wtn-zyme/0",
    ] {
        let mut tampered = v.clone();
        *tampered.pointer_mut(p).unwrap() = Value::Null;
        assert!(restore(&tampered).is_err());
    }
    assert!(push::capture(&dir, &a, &b).is_none());
    assert!(push::capture(&dir, &c, &c).is_none());
    for depth in ["2", "3"] {
        let clone = owned.0.join(depth);
        run(&[
            "clone",
            "--no-local",
            "-q",
            "--depth",
            depth,
            "--no-checkout",
            ".",
            clone.to_str().unwrap(),
        ]);
        assert_eq!(push::capture(&clone, &a, &c).is_some(), depth == "3");
    }
    let tree = run(&["rev-parse", "HEAD^{tree}"]);
    let m = run(&["commit-tree", &tree, "-p", &c, "-p", &a, "-m", "two"]);
    run(&["update-ref", "HEAD", &m]);
    for start in [&a, &b, &c] {
        assert!(push::capture(&dir, start, &m).is_none());
    }
    fs::write(dir.join("excess.rs"), "0\n".repeat(crate::LIMIT + 1))?;
    let d = commit("over");
    fs::write(dir.join("last.rs"), "fn last_ok(){}\n")?;
    let e = commit("tail");
    let view = |base: &str| -> Result<Value> {
        let mut g = Graph::default();
        git::load(&mut g, &dir, false, "HEAD")?;
        g.compare_push(&dir, Some(base))?;
        Ok(g.report())
    };
    assert_eq!(view(&d)?["ok"], true);
    assert_eq!(view(&m)?["ok"], false);
    assert_eq!(view(&m)?["push"][1][3], e);
    Ok(())
}
