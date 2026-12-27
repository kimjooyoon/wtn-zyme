use super::*;

pub(super) fn queries(jobs: &[Value]) -> Vec<Value> {
    jobs.iter()
        .map(|j| json!([52,{"call":"task","args":["run",j["op"],j["args"]],"tokens":4096,"remaining":8192}]))
        .collect()
}

pub(super) fn verify(jobs: &[Value], results: &[Value]) -> R<Vec<Value>> {
    if jobs.is_empty() || jobs.len() != results.len() {
        return Err("Zyme cardinality");
    }
    let rejected = json!({"rejected":"shape"});
    jobs.iter()
        .zip(results)
        .map(|(job, result)| {
            let Some([code, reply]) = result.as_array().map(Vec::as_slice) else {
                return Err("Zyme envelope");
            };
            if code != 52 {
                return Err("Zyme opcode");
            }
            let want = &job["want"];
            let value = if want.is_null() {
                if reply["fault"] != "shape" || reply.get("data").is_some() {
                    return Err("Zyme rejection");
                }
                &rejected
            } else {
                if !reply["fault"].is_null() || !reply["next"].is_null() || reply["n"] != 1 {
                    return Err("Zyme page");
                }
                let Some([item]) = reply["data"].as_array().map(Vec::as_slice) else {
                    return Err("Zyme data");
                };
                if item.as_object().is_none_or(|fields| fields.len() != 3)
                    || item["authority"] != "none"
                    || item["dispatch"].as_bool() != Some(false)
                    || item["preview"] != *want
                {
                    return Err("Zyme preview");
                }
                &item["preview"]
            };
            Ok(json!({"key":job["key"],"op":job["op"],"value":value}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cases() -> [Value; 2] {
        [
            job(
                "peer/read",
                "mode",
                json!([["2025-11-25", false], "read", "body"]),
                json!({"hold":"original_required"}),
            ),
            job("peer/stale", "bind", json!([]), Value::Null),
        ]
    }

    fn success() -> Value {
        json!([52,{"n":1,"data":[{"authority":"none","dispatch":false,"preview":{"hold":"original_required"}}]}])
    }

    #[test]
    fn queries_and_proof_keep_the_job_order() {
        let jobs = cases();
        assert_eq!(
            queries(&jobs),
            vec![
                json!([52,{"call":"task","args":["run","body_mode",[["2025-11-25",false],"read","body"]],"tokens":4096,"remaining":8192}]),
                json!([52,{"call":"task","args":["run","body_bind",[]],"tokens":4096,"remaining":8192}]),
            ]
        );
        let mut ok = success();
        ok[1]["next"] = Value::Null;
        ok[1]["fault"] = Value::Null;
        let mut replies = [ok, json!([52,{"fault":"shape","n":0}])];
        assert_eq!(
            verify(&jobs, &replies).unwrap(),
            vec![
                json!({"key":"peer/read","op":"body_mode","value":{"hold":"original_required"}}),
                json!({"key":"peer/stale","op":"body_bind","value":{"rejected":"shape"}}),
            ]
        );
        replies.reverse();
        assert!(verify(&jobs, &replies).is_err());
    }

    #[test]
    fn shape_requires_a_fault_and_no_data_field() {
        let jobs = cases();
        for bad in [
            json!({}),
            json!({"fault":"denied"}),
            json!({"fault":"shape","data":null}),
            json!({"fault":"shape","data":[]}),
            json!({"fault":"shape","data":[{"preview":null}]}),
        ] {
            assert!(verify(&jobs, &[success(), json!([52, bad])]).is_err());
        }
    }

    #[test]
    fn requires_the_exact_unprivileged_preview() {
        let jobs = cases();
        for (key, value) in [
            ("authority", json!("owner")),
            ("dispatch", json!(true)),
            ("dispatch", json!(0)),
            ("preview", json!({"hold":"missing_scope"})),
            ("preview", json!({"hold":"original_required","extra":1})),
            ("extra", Value::Null),
        ] {
            let mut reply = success();
            reply[1]["data"][0][key] = value;
            assert!(verify(&jobs[..1], &[reply]).is_err());
        }
        for field in ["authority", "dispatch", "preview"] {
            let mut reply = success();
            reply[1]["data"][0].as_object_mut().unwrap().remove(field);
            assert!(verify(&jobs[..1], &[reply]).is_err());
        }
    }

    #[test]
    fn requires_one_complete_row_per_result() {
        let jobs = cases();
        let mut extra = success();
        let data = extra[1]["data"].as_array_mut().unwrap();
        data.push(data[0].clone());
        for bad in [
            extra,
            json!([52,{"n":1}]),
            json!([52,{"n":1,"data":[]}]),
            json!([52,{"n":1,"data":[null]}]),
            json!([52]),
            json!([52, success()[1], null]),
            json!([53, success()[1]]),
            json!({"0":52,"1":success()[1]}),
        ] {
            assert!(verify(&jobs[..1], &[bad]).is_err());
        }
        for (key, value) in [
            ("n", json!(2)),
            ("n", Value::Null),
            ("fault", json!("shape")),
            ("next", json!(0)),
        ] {
            let mut reply = success();
            reply[1][key] = value;
            assert!(verify(&jobs[..1], &[reply]).is_err());
        }
    }

    #[test]
    fn empty_short_and_long_batches_fail() {
        let jobs = cases();
        assert_eq!(verify(&[], &[]), Err("Zyme cardinality"));
        assert_eq!(verify(&jobs, &[success()]), Err("Zyme cardinality"));
        assert_eq!(
            verify(&jobs[..1], &[success(), success()]),
            Err("Zyme cardinality")
        );
    }
}
