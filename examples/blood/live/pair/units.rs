use super::*;
use std::io::{self, Read};

fn account(key: &str, dir: &str, pool: &str, input: &[u8]) -> Result<Value> {
    let phase = match key {
        "choice" => 1217,
        "approval" => 1218,
        _ => return Err("phase".into()),
    };
    let bin = format!("zyme-{key}");
    let mut units = Vec::new();
    let mut rebuilt = false;
    let mut finished = false;
    let mut reused = 0;
    for message in serde_json::Deserializer::from_slice(input).into_iter::<Value>() {
        let row = message?;
        if finished {
            return Err("cargo_trailing".into());
        }
        match row["reason"].as_str() {
            Some("build-finished") if row["success"] == true => finished = true,
            Some("build-script-executed" | "compiler-message") => (),
            Some("compiler-artifact") => {
                let id = row["package_id"].as_str().ok_or("package_id")?;
                let name = row["target"]["name"].as_str().ok_or("target_name")?;
                let fresh = row["fresh"].as_bool().ok_or("fresh")?;
                if id.starts_with("registry+") {
                    let features = row["features"]
                        .as_array()
                        .ok_or("features")?
                        .iter()
                        .map(|f| f.as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                        .ok_or("feature")?;
                    units.push((id.to_owned(), name.to_owned(), features, fresh));
                    reused += usize::from(fresh);
                } else if id.starts_with("path+")
                    && !rebuilt
                    && !fresh
                    && name == bin
                    && row["manifest_path"] == format!("{dir}/Cargo.toml")
                    && row["executable"] == format!("{pool}/debug/{bin}")
                {
                    rebuilt = true;
                } else {
                    return Err("artifact_scope".into());
                }
            }
            _ => return Err("cargo_message".into()),
        }
    }
    if !rebuilt || !finished || units.is_empty() {
        return Err("cargo_incomplete".into());
    }
    units.sort_unstable();
    let mut out = json!({"v":1,"phase":phase,"bin":bin,"rebuilt":rebuilt,"external":units.len(),"reused":reused});
    out["units"] = json!(units);
    Ok(out)
}

pub(crate) fn run(key: &str, dir: &str, pool: &str) -> Result<Value> {
    const MAX: usize = 4 << 20;
    let mut bytes = Vec::new();
    io::stdin().take(MAX as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX {
        return Err("cargo_limit".into());
    }
    let evidence = account(key, dir, pool, &bytes)?;
    let mut summary = evidence.clone();
    summary.as_object_mut().unwrap().remove("units");
    eprintln!("{summary}");
    Ok(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_rebuilt_local_target_and_its_registry_dependencies_count() {
        let external = json!({"reason":"compiler-artifact","package_id":"registry+source#dep@1","target":{"name":"dep"},"features":["one"],"fresh":true});
        let local = json!({"reason":"compiler-artifact","package_id":"path+file:///p","manifest_path":"/p/Cargo.toml",
        "target":{"name":"zyme-choice"},"fresh":false,"executable":"/pool/debug/zyme-choice"});
        let end = json!({"reason":"build-finished","success":true});
        let fixture = |a: &[&Value]| {
            a.iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let read = |rows: &[&Value]| account("choice", "/p", "/pool", fixture(rows).as_bytes());
        let row = read(&[&external, &local, &end]).unwrap();
        assert_eq!(row["reused"], 1);
        assert_eq!(row["external"], 1);
        assert_eq!(row["phase"], 1217);
        assert_eq!(
            row["units"][0],
            json!(["registry+source#dep@1", "dep", ["one"], true])
        );
        for (key, wrong) in [
            ("fresh", json!(true)),
            ("package_id", json!("git+other")),
            ("executable", json!("/tmp/zyme-choice")),
            ("manifest_path", json!("/tmp/Cargo.toml")),
            ("target", json!({"name":"zyme-approval"})),
        ] {
            let mut copy = local.clone();
            copy[key] = wrong;
            assert!(read(&[&external, &copy, &end]).is_err());
        }
        assert!(read(&[&external, &end]).is_err());
        assert!(read(&[&local, &end]).is_err());
        assert!(read(&[&external, &local]).is_err());
        assert!(read(&[&external, &local, &local, &end]).is_err());
        assert!(read(&[&external, &local, &end, &external]).is_err());
        assert!(
            read(&[
                &external,
                &local,
                &json!({"reason":"build-finished","success":false})
            ])
            .is_err()
        );
    }
}
