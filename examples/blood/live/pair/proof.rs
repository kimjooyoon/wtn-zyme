use super::*;

fn expected(key: &str, k: &Value) -> Result<Vec<String>> {
    let strings = |data: &Value| -> Result<Vec<String>> {
        data.as_array()
            .filter(|a| !a.is_empty())
            .ok_or("labels")?
            .iter()
            .map(|v| v.as_str().map(String::from).ok_or_else(|| "theorem".into()))
            .collect()
    };
    if key == "approval" {
        return strings(&k["live"]);
    }
    let mut names = strings(&k["packet"])?;
    let cases = strings(&k["cases"])?;
    for i in 0..9 {
        names.extend(cases.iter().map(|prefix| format!("{prefix}{i}")));
    }
    Ok(names)
}

pub(in crate::live) fn names(item: Capture, spec: &Value, live: &str) -> Result<Value> {
    let kernel = &spec["kernel"];
    let prefix = if item.scope == "approval" {
        "Approval"
    } else {
        "Selector"
    };
    if kernel["verifier"] != "blood-lean"
        || kernel["audit"] != "Rewards.audit"
        || kernel["static"]
            .as_object()
            .is_none_or(|m| m.len() != item.units.len())
    {
        return Err("decision_scope".into());
    }
    let mut total = 0;
    for unit in item.units {
        let p = Path::new(item.source).with_file_name(format!("{unit}.lean"));
        let text = fs::read_to_string(p)?;
        let list = declarations(&text);
        let markers = text.replace(&format!("\x60\x60{prefix}."), "\x60\x60");
        if list.is_empty() || kernel["static"][*unit] != json!(list) || references(&markers) != list
        {
            return Err(format!("module_coverage:{unit}").into());
        }
        total += list.len();
    }
    let declared = declarations(live);
    if declared != expected(item.scope, kernel)? || references(live) != declared {
        return Err("decision_witnesses".into());
    }
    let controls = fs::read_to_string(item.audit)?;
    let refused = declarations(&controls);
    if controls.lines().next() != Some(&format!("import {}", crate::name(item.source)))
        || refused.is_empty()
        || json!(refused) != kernel["reject"]
        || references(&controls) != refused
        || wtn_zyme::blood_live::excluded(&controls).is_err()
    {
        return Err("refusal_coverage".into());
    }
    Ok(json!({"static":total,"live":declared.len(),"rejected":refused.len()}))
}
