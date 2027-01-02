use crate::{R, Value, json, library::hash, tranche::Step};

pub(crate) mod custody;
pub(crate) mod images;
mod succession;

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2250,
        key: "checkpoint.cutover",
        name: "pq_cutover",
        fields: &[
            "0 inventory|1 anchor|2 review|3 action|[4] binding|pq-images.2|[pins,plan,reviewed,observed]",
        ],
        tags: "pq_cutover wtn post quantum ml-dsa-87 ml-dsa-65 pq-anchor pq-cutover pq-action wallet validator treasury award recovery hold image_manifest pq-images package",
        out: "zero-based image differences, no authority",
        after: None,
    },
    Step {
        id: 2251,
        key: "checkpoint.handover",
        name: "pq_handover",
        fields: &[
            "v1 archive 0 profile|1 pins|profile|plan|[stage|read,pins,now_s,age_s,reply|null] | v2 pq_succession",
        ],
        tags: "pq_handover pq-handover WTN first appointments founder pool custody external_latest lost acknowledgement",
        out: "redacted hold, reported scope and time only, no signature verification or retry",
        after: Some(2250),
    },
    Step {
        id: 2252,
        key: "checkpoint.custody",
        name: "pq_custody",
        fields: &[
            "0 profile|1 inputs|2 prompt|3 proof|4 appointments|5 archive|profile|opening|[pins,retained_b64,now_s,elapsed_s,(reply|null)|(statement,prompt_lf,reply?)]",
        ],
        tags: "pq_custody pq-custody WTN founder rewards opening challenge receipt retained ML-DSA-87 signer prompt role bytes signatures quorum appointments offline verify 17 88 opening_archive conservation",
        out: "offline preview, no authority or retry",
        after: Some(2251),
    },
    Step {
        id: 2253,
        key: "checkpoint.rekey",
        name: "pq_rekey",
        fields: &["0 source|1 pins|2 restart|3 limits|rekey profile"],
        tags: "pq_rekey pq-rekey WTN ML-DSA-87 planned device replacement same_images retiring incoming restart",
        out: "discovery only, no dispatch or authority",
        after: None,
    },
    Step {
        id: 2254,
        key: "checkpoint.succession",
        name: "pq_succession",
        fields: &["0 source|1 policy|2 restart|3 pins|profile|[mandate_sha256,first.next|null]"],
        tags: "pq_succession pq-succession WTN ML-DSA-87 mandate owner retirement first read restore",
        out: "read prefix only, no verification or authority",
        after: None,
    },
];

const SOURCE: &str = "67f2e5bcf62565b2cf86b9fb2b436504c40f2235";
const ID: &str = "wtn.native.pq-images.2";
const ROLES: &str = "39c48b12e36e26d759b80463382e6225309030750daccc2015ad96ef654b3c21";

fn summary(v: &Value) -> R<Value> {
    let bad = (27, 0);
    if v["id"] != ID
        || v["basis"] != "operator_files_only"
        || !["ready", "sign", "activation", "retry"]
            .iter()
            .all(|s| v[*s] == false)
        || !["runtime", "legacy_disabled", "issuer_authorized", "current"]
            .iter()
            .all(|s| v.get(*s).is_some_and(Value::is_null))
        || !v["authority"].as_array().is_some_and(Vec::is_empty)
    {
        return Err(bad);
    }
    let rows = v["images"].as_array().filter(|a| a.len() == 9).ok_or(bad)?;
    let mut names = [[""; 2]; 9];
    let mut blocked = serde_json::Map::new();
    let mut first = None;
    for (i, row) in rows.iter().enumerate() {
        let err = (27, i);
        let [role, name, status, n, digest] = row.as_array().ok_or(err)?.as_slice() else {
            return Err(err);
        };
        names[i] = [
            role.as_str().filter(|s| s.len() <= 32).ok_or(err)?,
            name.as_str().filter(|s| s.len() <= 32).ok_or(err)?,
        ];
        match status.as_str() {
            Some("observed")
                if n.as_u64().is_some_and(|n| (1..=256 << 20).contains(&n))
                    && digest.as_str().is_some_and(|s| {
                        s.len() == 64
                            && s.bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    }) => {}
            Some(reason @ ("absent" | "changed" | "refused" | "unknown"))
                if n.is_null() && digest.is_null() =>
            {
                first.get_or_insert(name);
                blocked
                    .entry(reason)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or(err)?
                    .push(json!(i));
            }
            _ => return Err(err),
        }
    }
    let next = if blocked.is_empty() {
        "independent_image_review"
    } else {
        "incomplete_image_set"
    };
    if v["complete"] != blocked.is_empty() || v["next"] != next || hash(&json!(names)) != ROLES {
        return Err(bad);
    }
    Ok(json!({"first":first,"blocked_rows":blocked,"next":next,"verified":false}))
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    let [arg] = args else {
        return Err((27, 0));
    };
    let mut out = match op {
        "pq_handover" => handover(arg)?,
        "pq_custody" => custody::inspect(arg)?,
        "pq_rekey" => rekey(arg)?,
        "pq_succession" => succession::inspect(arg)?,
        "pq_cutover" => match arg.as_u64() {
            Some(0) => {
                json!({"wtn":SOURCE,"argv":["wtn-asset","pq-cutover","BIN_DIR"],"hold_exit":2,"input":ID})
            }
            Some(1) => {
                json!({"argv":["wtn-asset","pq-anchor"],"stdin":["policy.json","1.ml65"],"encoding":"concatenated_bytes","height":1})
            }
            Some(2) => {
                json!({"argv":["wtn-asset","pq"],"pointer":"/transition/floor/observe/cutover","v":2,
                "from":"wtn.native.ml-dsa-65.1","to":"wtn.native.ml-dsa-87.1","cutover_hold":2})
            }
            Some(3) => {
                json!({"argv":["wtn-asset","pq"],"id":"wtn.native.pq-action.1",
                "pointer":"/transition/floor/observe/cutover/finality/action","cutover_hold":2})
            }
            None if arg
                .as_array()
                .is_some_and(|v| v.len() == 1 && v[0].as_u64() == Some(4)) =>
            {
                images::hint()
            }
            None if arg.is_array() => images::preview(arg)?,
            None if arg.is_object() => images::inventory(arg)?,
            _ => return Err((27, 0)),
        },
        _ => return Err((27, 0)),
    };
    out["authority"] = json!([]);
    out["ready"] = json!(false);
    out["current"] = Value::Null;
    out["sign"] = json!(false);
    out["retry"] = json!(false);
    Ok(out)
}

const PREFIX: &str = "bc5d3325ef900c65592362d51ae922702bd4b5b026efbabb1d8a6136c5df1c26";
const HANDOVER: &str = "wtn.native.pq-handover.1";
const REVISION: &str = "f85de2e8b9e6492b1b424c934759cb54342fa7be";
const CONTRACT: &str = "54067122ca9e741d7d72c947c81b2650a26218fce662eae0fac9d6e13d7671f6";
const HEAD: &str = "992cd0ed74b4a320d92f130d4d990ed7cd7094d71d6203f95571b5c630b93c83";
const SUITE: &str = "wtn.native.ml-dsa-87.1";
const SECONDS: u64 = 90;
const BAD: crate::Fault = (27, 0);

fn rekey(v: &Value) -> R<Value> {
    const SOURCE: &str = "abbf873084da585d46ea3f329dd47133e9c3e351";
    const CONTRACT: &str = "7688adef74a49d4413564522daeb29effcfe2b04734df18a4fad643fae1849ef";
    const ID: &str = "wtn.native.pq-rekey.1";
    let mut view = match v.as_u64() {
        Some(0) => {
            json!({"wtn":SOURCE,"argv":["wtn-asset","pq"],"pointer":"/transition/floor/observe/rekey",
            "id":ID,"sha256":CONTRACT,"hold_exit":2})
        }
        Some(1) => json!({"pins":["previous_trust","previous_checkpoint","checkpoint_trust",
            "release_trust","latest_checkpoint","reviewed_images","previous_state","plan"],
            "source":"outside_restore_domain","candidate_as_pin":false}),
        Some(2) => {
            json!({"argv":["wtn-asset","pq-rekey","read","BIN_DIR","PRIVATE_DIR","EIGHT_PINS"],
            "retain":["previous_certificate","proposal","18_signature_lists","next_certificate"],
            "each_read":"new_challenge","reuse_reply":false,"repeat_advance":false})
        }
        Some(3) => {
            json!({"suite":SUITE,"images":"same_nine","requires":["retiring_quorums","all_incoming_keys"],
            "lost_quorum":"hold","pq-floor read":"local_only","next_release":"replacement_checkpoint_and_distinct_images"})
        }
        None if v["id"] == ID
            && v.as_object().is_some_and(|m| m.len() == 24)
            && hash(v) == CONTRACT =>
        {
            json!({"profile_match":true,"next":["pq_rekey",1],"scope":"discovery_only"})
        }
        _ => return Err(BAD),
    };
    for key in ["verified", "write", "activation"] {
        view[key] = json!(false);
    }
    Ok(view)
}

fn hexword(s: &str) -> bool {
    s.len() == 64
        && s.bytes().any(|c| c != b'0')
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn distinct(v: &Value, n: usize) -> bool {
    v.as_array().is_some_and(|a| {
        a.len() == n
            && a.iter()
                .enumerate()
                .all(|(i, k)| k.as_str().is_some_and(hexword) && !a[..i].contains(k))
    })
}

fn counts(
    v: &Value,
    slots: impl IntoIterator<Item = usize, IntoIter: ExactSizeIterator>,
) -> R<&[Value]> {
    let slots = slots.into_iter();
    let rows = v.as_array().filter(|a| a.len() == slots.len()).ok_or(BAD)?;
    for (i, slot) in slots.enumerate() {
        let bounds = match slot {
            0 | 4 | 5 | 9 => 3..=3,
            10 | 15 => 3..=64,
            _ => 1..=64,
        };
        if !rows[i].as_u64().is_some_and(|n| bounds.contains(&n)) {
            return Err((27, i));
        }
    }
    Ok(rows)
}

fn base(mode: &str, pins: &Value) -> Value {
    json!({"id":HANDOVER,"op":mode,"suite":SUITE,"candidate":pins,"height":1,"head":HEAD,
        "scope":"detached_handover_only","ledger_replayed":false,"approved":false,
        "genesis_signatures":3,"issued_period":0,"issued":10_000_000_000_000u64,"mint":0,"balance_delta":0,
        "chain_write":false,"local_write":mode=="stage","operator_model":"single","independent_control":null,
        "external_pins_authenticated":null,"issuer_authorized":null,"current":null,"runtime":null,
        "sign":false,"install":false,"activation":false,"authority":[],"ready":false,"retry":false})
}

fn statement(pins: &Value, s: &Value) -> R<()> {
    let roots = &s[11];
    if !distinct(pins, 6)
        || !distinct(roots, 16)
        || s.as_array().map(Vec::len) != Some(12)
        || s[9] != pins[4]
        || [1, 2, 3, 15]
            .iter()
            .enumerate()
            .any(|(i, j)| roots[*j] != pins[i])
    {
        return Err(BAD);
    }
    let header = hash(&json!([&s.as_array().ok_or(BAD)?[..9], s[10]]));
    if header != PREFIX || hash(s) != pins[5] {
        return Err(BAD);
    }
    Ok(())
}

fn plan(v: &Value) -> R<Value> {
    let pins = &v["candidate"];
    let s = &v["statement"];
    statement(pins, s)?;
    let mut expected = base("plan", pins);
    expected["statement"] = s.clone();
    if v != &expected {
        return Err(BAD);
    }
    Ok(json!({"op":"plan","next":"independent_pin_review","use_candidate_as_pin":false}))
}

fn receipt(mode: &str, pins: &Value, now: u64, elapsed: u64, v: &Value) -> R<Value> {
    if !matches!(mode, "stage" | "read") || !distinct(pins, 6) {
        return Err(BAD);
    }
    if v.is_null() {
        return Ok(json!({"op":mode,"result":"unknown","next":"fresh_read"}));
    }
    let counts = counts(&v["signature_counts"], 0..16)?;
    let checked = v["checked_at"].as_u64().ok_or(BAD)?;
    let end = v["expires_at"].as_u64().ok_or(BAD)?;
    let start = end.checked_sub(SECONDS).ok_or(BAD)?;
    let mut expected = base(mode, pins);
    expected["signature_counts"] = json!(counts);
    expected["checked_at"] = json!(checked);
    expected["expires_at"] = json!(end);
    expected["challenge_verified"] = json!(true);
    expected["next"] = json!("read");
    if v != &expected || crate::checkpoint::observe(&[start, start, end, checked, 0])? != 1 {
        return Err(BAD);
    }
    let within = crate::checkpoint::observe(&[start, checked, end, now, elapsed])? == 1;
    let next = if mode == "read" && within {
        "independent_checkpoint_review"
    } else {
        "fresh_read"
    };
    Ok(json!({"op":mode,"within_window":within,"next":next,"basis":"reported_fields_only"}))
}

fn handover(v: &Value) -> R<Value> {
    let mut view = if v.as_u64() == Some(0) {
        json!({"wtn":REVISION,"argv":["wtn-asset","pq"],"pointer":"/transition/floor/handover",
            "id":HANDOVER,"sha256":CONTRACT,"hold_exit":2})
    } else if v.as_u64() == Some(1) {
        json!({"pins":["policy_root","founder_root","pool_root","latest_root","artifact","checkpoint"],
          "observed":["stage|read","pins","now_s","age_s","reply|null"],
          "ttl_s":SECONDS,"source":"outside_restore_domain"})
    } else if v.is_object()
        && v["id"] == HANDOVER
        && v.get("op").is_none()
        && v.as_object().is_some_and(|m| m.len() == 35)
        && hash(v) == CONTRACT
    {
        json!({"argv":["wtn-asset","pq-handover","plan","BIN_DIR"],"next":"independent_pin_review",
          "use_candidate_as_pin":false,"external_latest_quorum":v["external_latest_quorum"]})
    } else if v.is_object() && v["op"] == "plan" {
        plan(v)?
    } else if let Some([mode, pins, now, elapsed, report]) = v.as_array().map(Vec::as_slice) {
        receipt(
            mode.as_str().ok_or(BAD)?,
            pins,
            now.as_u64().ok_or(BAD)?,
            elapsed.as_u64().ok_or(BAD)?,
            report,
        )?
    } else {
        return Err(BAD);
    };
    view["verified"] = json!(false);
    view["activation"] = json!(false);
    view["write"] = json!(false);
    Ok(view)
}
