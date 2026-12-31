use super::*;
use crate::native::duel::receipt;
use std::{fs, path::PathBuf};

pub(in crate::native::duel) const FILE: &str =
    "wtn-zyme/source/src/native/duel/phase/events/sequence/isolation.rs";

pub(super) struct Sampler {
    exe: Option<PathBuf>,
    bins: Option<Value>,
}

impl Sampler {
    pub(super) fn capture(
        &self,
        cmd: Command,
        root: &Path,
        input: &[u8],
        max: usize,
    ) -> Result<launch::Output> {
        match &self.exe {
            Some(meter) => launch::via(meter, cmd, root, input, max),
            None => launch::capture(cmd, root, input, max),
        }
    }

    pub(super) fn check_bins(&self, wtn: &str, bridge: &str) -> Result<()> {
        check(
            wtn != bridge
                && self
                    .bins
                    .as_ref()
                    .is_none_or(|b| *b == json!([wtn, bridge])),
            "series_binaries",
        )
    }
}

fn match_meter(ledger: &Value, sha: &str) -> Result<()> {
    let raw = &ledger["raw"];
    receipt::check_meter(&raw["meter"])?;
    check(
        raw["meter"][1] == sha && raw["bins"][0] != sha && raw["bins"][1] != sha,
        "series_meter_pin",
    )
}

fn observed(word: &str, op: &str, ledger: Option<&Value>) -> Result<(Value, Value)> {
    let meter = path("ZYME_METER")?;
    let sha = hash(&fs::read(&meter)?);
    if let Some(row) = ledger {
        match_meter(row, &sha)?;
    }
    let probe = launch::probe(&meter)?;
    let sampler = Sampler {
        exe: Some(meter.clone()),
        bins: ledger.map(|v| v["raw"]["bins"].clone()),
    };
    let outcome = collect(word, op, &sampler)?;
    check(sha == hash(&fs::read(&meter)?), "series_meter_changed")?;
    Ok((outcome, json!(["wait4_child_ns_B", sha, probe])))
}

pub(in crate::native) fn measure(word: &str, op: &str) -> Result<Value> {
    if std::env::var_os("ZYME_METER").is_none() {
        return collect(
            word,
            op,
            &Sampler {
                exe: None,
                bins: None,
            },
        );
    }
    let (mut v, row) = observed(word, op, None)?;
    v["meter"] = row;
    Ok(v)
}

fn base(ledger: &Value) -> Result<Value> {
    Ok(json!([
        ledger["binding"],
        ledger["platform"],
        hash(&serde_json::to_vec(ledger)?)
    ]))
}

pub(super) fn basis(graph: &Value, ledger: &Value, v: &Value) -> Result<Value> {
    let mut bound = base(ledger)?;
    if graph["files"].get(FILE).is_some() {
        let row = &v["basis"][3];
        receipt::check_meter(row)?;
        match_meter(ledger, row[1].as_str().ok_or("series_meter_pin")?)?;
        bound
            .as_array_mut()
            .ok_or("series_basis")?
            .push(row.clone());
    }
    check(v["basis"] == bound, "series_basis")?;
    Ok(bound)
}

pub(in crate::native::duel) fn series(graph: &Value, ledger: &Value) -> Result<Value> {
    let chain = attached(graph, "16", ledger, &[], "152")?;
    let result = attached(graph, "16", ledger, &[], "154")?;
    order::validate_series(graph, ledger, [&chain, &result["control"], &result])?;
    println!("{chain}\n{}", result["control"]);
    Ok(result)
}

pub(in crate::native::duel) fn attached(
    graph: &Value,
    word: &str,
    ledger: &Value,
    evidence: &[String],
    op: &str,
) -> Result<Value> {
    let n = join::count(word).map_err(|_| "series_domain")?;
    let v = match evidence {
        [] => {
            check(graph["files"].get(FILE).is_some(), "series_meter_graph")?;
            let (mut v, row) = observed(word, op, Some(ledger))?;
            let mut bound = base(ledger)?;
            bound.as_array_mut().ok_or("series_basis")?.push(row);
            if op == "154" {
                v["control"]["basis"] = bound.clone();
            }
            v["basis"] = bound;
            v
        }
        [file, pin] => {
            let raw = crate::gate::read(file, 16384)?;
            check(hash(&raw) == *pin, "series_pin")?;
            crate::record::record(&raw)?
        }
        _ => return Err("series_args".into()),
    };
    let bound = basis(graph, ledger, &v)?;
    let bins = &ledger["raw"]["bins"];
    match op {
        "154" => order::validate(&v, n, bins, &bound, graph),
        "153" => replies::validate(&v, n, bins, &bound),
        _ => validate(&v, n, bins, &bound),
    }?;
    if evidence.is_empty() {
        return Ok(v);
    }
    Ok(json!([
        op.parse::<u8>()?,
        n,
        v["measure"]["eligible"],
        v["measure"]["ratio_milli"],
        v["measure"]["reasons"],
        false
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metering_depends_on_the_reviewed_graph_and_actual_images() {
        let monitor = hash(b"m");
        let a = hash(b"a");
        let b = hash(b"b");
        let ledger = json!({"binding":[9],"platform":"arm64_linux","raw":{"meter":["wait4_child_ns_B",monitor,[100,20000000]],"bins":[a,b]}});
        let mut graph = json!({"files":{}});
        let mut report = json!({"basis":base(&ledger).unwrap()});
        basis(&graph, &ledger, &report).unwrap();
        graph["files"][FILE] = json!(99);
        assert!(basis(&graph, &ledger, &report).is_err());
        let mut bound = report["basis"].take();
        bound
            .as_array_mut()
            .unwrap()
            .push(json!(["wait4_child_ns_B", monitor, [1, 8388609]]));
        report["basis"] = bound.clone();
        assert_eq!(basis(&graph, &ledger, &report).unwrap(), bound);
        assert!(basis(&json!({"files":{}}), &ledger, &report).is_err());
        for (ptr, value) in [
            ("/basis/0", json!([8])),
            ("/basis/1", json!("arm64_apple")),
            ("/basis/2", json!(monitor)),
            ("/basis/3/0", json!("wait4_outer_ns_B")),
            ("/basis/3/1", json!(hash(b"other"))),
            ("/basis/3/1", json!(a)),
            ("/basis/3/2", json!([1, 8388608])),
            ("/basis/3/2", json!([0, 8388609])),
            ("/basis/3/2", json!([8388609, 1])),
            ("/basis/3/2", json!([1, 8388609, 1])),
            ("/basis/3", json!(null)),
        ] {
            let mut bad = report.clone();
            *bad.pointer_mut(ptr).unwrap() = value;
            assert!(basis(&graph, &ledger, &bad).is_err(), "{ptr}");
        }
        let sampler = Sampler {
            exe: None,
            bins: Some(ledger["raw"]["bins"].clone()),
        };
        sampler.check_bins(&a, &b).unwrap();
        assert!(sampler.check_bins(&a, &a).is_err());
        assert!(sampler.check_bins(&b, &a).is_err());
        let mut bad = ledger.clone();
        bad["raw"]["bins"][0] = json!(monitor);
        assert!(match_meter(&bad, &monitor).is_err());
    }
}
