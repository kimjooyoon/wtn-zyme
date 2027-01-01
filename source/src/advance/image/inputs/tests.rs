use super::*;
use std::fs;
use std::os::unix::fs::symlink;

fn deps() -> String {
    let mut entries = vec!["examples/review-cost.rs".to_string()];
    entries.extend(DIRECT.iter().map(|(p, _)| format!("examples/../../{p}")));
    let files = entries.join(" ");
    let mut d = String::new();
    for output in [
        "review.o",
        "review.d",
        "review.bc",
        "/target/release/examples/review_cost-0123456789abcdef",
    ] {
        d.push_str(&format!("{output}: {files}\n\n"));
    }
    for path in entries {
        d.push_str(&format!("{path}:\n"));
    }
    d
}

fn latest(origin: &Value) -> Result<Value> {
    let mut build = json!([hash(b"exe"), hash(b"recipe"), [], [], null]);
    let trace = json!([input_id()?, [4088, hash(b"bc")]]);
    super::super::attach(&mut build, origin, 2048, json!(hash(b"obj")), &trace)?;
    Ok(build)
}

#[test]
fn dep_info_must_enumerate_only_the_same_inputs_for_every_output() -> Result<()> {
    let valid = deps();
    dependencies(valid.as_bytes())?;
    let path = "examples/../../src/award/index.rs";
    for bad in [
        valid.replacen(path, "examples/review-cost.rs", 1),
        valid.replace(path, "examples/../../not-present.rs"),
        valid.replace(path, "examples/../../../src/award/index.rs"),
        valid.replace(path, "examples/../../other/../src/award/index.rs"),
        valid.replace(&format!(" {path}"), ""),
        valid.replace("review.bc: ", "review.o: "),
        valid.replace("review.d: ", "other.d: "),
        valid.replace("0123456789abcdef", "xyz"),
        format!("{valid}# env-dep:OTHER=hidden\n"),
        format!("{valid}unexpected:\n"),
        format!("{valid}{path}:\n"),
        String::new(),
    ] {
        assert!(dependencies(bad.as_bytes()).is_err());
    }
    Ok(())
}

#[test]
fn exact_staged_file_required_even_when_length_still_matches() -> Result<()> {
    let root = std::env::temp_dir().join(format!("zyme-direct-{}", std::process::id()));
    fs::create_dir(&root)?;
    let result = (|| -> Result<()> {
        for (name, bytes) in DIRECT {
            let p = root.join(name);
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(p, bytes)?;
        }
        fs::write(root.join("bridge/review.d"), deps())?;
        let mut code = [0; 64];
        code[..4].copy_from_slice(b"BC\xc0\xde");
        fs::write(root.join("bridge/review.bc"), code)?;
        let v = capture(&root)?;
        verify(&v)?;
        assert_eq!(v, json!([input_id()?, [64, hash(&code)]]));
        let p = root.join(ENTRY);
        let copy = root.join("known.rs");
        let orig = fs::read(&p)?;
        let mut changed = orig.clone();
        changed[0] ^= 1;
        fs::write(&p, changed)?;
        assert!(capture(&root).is_err());
        fs::remove_file(&p)?;
        fs::write(&copy, orig)?;
        symlink(&copy, &p)?;
        assert!(capture(&root).is_err());
        fs::remove_file(&p)?;
        assert!(capture(&root).is_err());
        fs::rename(&copy, &p)?;
        fs::rename(root.join("tests"), root.join("outside"))?;
        symlink(root.join("outside"), root.join("tests"))?;
        assert!(capture(&root).is_err());
        Ok(())
    })();
    fs::remove_dir_all(&root)?;
    result
}

#[test]
fn bitcode_is_bounded_and_covered_through_the_last_byte() -> Result<()> {
    let mut buf = vec![0; 32769];
    buf[..4].copy_from_slice(b"BC\xc0\xde");
    let n = buf.len() as u64;
    let id = bitcode(buf.as_slice(), n)?;
    *buf.last_mut().unwrap() = 1;
    assert_ne!(id, bitcode(buf.as_slice(), n)?);
    for len in [0, 23, n - 1, n + 1, MAX_BITCODE + 1] {
        assert!(bitcode(buf.as_slice(), len).is_err());
    }
    buf[..4].fill(0);
    assert!(bitcode(buf.as_slice(), n).is_err());
    buf[..4].copy_from_slice(b"\xde\xc0\x17\x0b");
    buf[8..12].copy_from_slice(&20u32.to_le_bytes());
    buf[12..16].copy_from_slice(&((n - 20) as u32).to_le_bytes());
    assert!(bitcode(buf.as_slice(), n).is_err());
    buf[20..24].copy_from_slice(b"BC\xc0\xde");
    assert_eq!(bitcode(buf.as_slice(), n)?, json!([n, hash(&buf)]));
    Ok(())
}

#[test]
fn stage_receipt_survives_only_at_its_own_origin() -> Result<()> {
    let op = json!(["a".repeat(40), 71, 1]);
    let base = latest(&op)?;
    let read = |b: &Value| super::super::verify_object(b, &op);
    read(&base)?;
    for (p, v) in [
        ("/4/0", json!(1)),
        ("/4/1", json!(777)),
        ("/4/2", json!(hash(b"other"))),
        ("/4/4/0/0", json!(1)),
        ("/4/4/0/1", json!(hash(b"extra"))),
        ("/4/4/1/0", json!(4087)),
        ("/4/4/1/1", json!(hash(b"bc2"))),
        ("/4/4", Value::Null),
    ] {
        let mut b = base.clone();
        *b.pointer_mut(p).unwrap() = v;
        assert!(read(&b).is_err());
    }
    let mut old = base.clone();
    old[4].as_array_mut().unwrap().pop();
    old[4][0] = json!(1);
    assert!(read(&old).is_err());
    old[4][3] = json!(super::super::binding(&old, &op, 2048, &old[4][2])?);
    read(&old)?;
    let other = json!(["a".repeat(40), 72, 1]);
    assert!(super::super::verify_object(&base, &other).is_err());
    let mut altered = base.clone();
    let mut trace = base[4][4].clone();
    trace[1][1] = json!(hash(b"new"));
    super::super::attach(&mut altered, &op, 2048, base[4][2].clone(), &trace)?;
    read(&altered)?;
    let mut held = vec![];
    let mut a = base;
    a[3] = json!([1, "elf", 24, "x", []]);
    altered[3] = a[3].clone();
    super::super::drift(&a, &altered, [24, 24], &mut held)?;
    assert_eq!(held, ["llvm_bitcode"]);
    Ok(())
}
