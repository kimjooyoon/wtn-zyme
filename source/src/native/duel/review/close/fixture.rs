use super::{IDS, Result, Value, check, hash, json, market};
use serde_json::to_vec;

struct Offer {
    source: Value,
    query: Value,
    page: Value,
    control: Value,
    view: Value,
}

fn item(s: usize, i: usize, host: &Value, revision: &str) -> Result<Offer> {
    let proof = hash(b"x");
    let pending = (s == 1 && i % 4 == 1) || i == 7;
    let middle = if pending { "wait" } else { "middle" };
    let mismatch = s == 2 && i < 2;
    let maker = if mismatch && i == 0 { "other" } else { "maker" };
    let term = if mismatch && i == 1 {
        hash(b"y")
    } else {
        proof.clone()
    };
    let lines = [
        format!("offer left buyer 21 {maker} sha256-{term}"),
        format!("# missing {s} {i}"),
        format!("offer {middle} buyer 40 maker sha256-{proof}"),
        format!("offer right buyer 21 maker sha256-{proof}"),
    ];
    let hash0 = hash(format!("wtn quote v2\n0\n{}", lines.join("\n")).as_bytes());
    let mut approval = json!({"payer":"buyer","offers":lines,"cost":82,"refused":null,
        "shortfall":0,"spend":{"free":0,"earned":82}});
    let mut purchase = json!({"v":1,"free":0,"offers":lines});
    let id = if i % 2 == 1 {
        let scope = hash(b"review");
        approval["approval"] = json!(scope);
        purchase["approval"] = json!(scope);
        purchase["v"] = json!(2);
        hash(&to_vec(&("wtn-route-v1", scope, hash0))?)
    } else {
        hash0
    };
    approval["quote_id"] = json!(id);
    purchase["quote_id"] = json!(id);
    let args = json!({"ids":["left",middle,"right"],"purchase":purchase});
    let ticket = json!([
        1,
        "buy",
        hash(&to_vec(&("zyme.recovery.1", host, "buy", &args))?),
        3
    ]);
    let terms = if mismatch {
        "unknown"
    } else if pending {
        "not_paid"
    } else {
        "paid"
    };
    let mut page = json!({"day":0,"revision":revision,"positions":[0,1,0],"rows":[[21,2,19,0,19,0],[40,2,38,0,38,0]],
        "columns":["gross","fee","net","free","earned","day"],"purchase":{
            "v":purchase["v"],"orders":3,"quote_id":id,"payment":terms,"retry_payment":false,
            "content":"unchecked","submission":"unproven","funding":"unverified"}});
    if mismatch {
        page["purchase"]["reason"] = json!("delivery_mismatch");
    }
    if pending {
        page["positions"][1] = json!("offered");
        page["rows"].as_array_mut().ok_or("close_summary")?.pop();
    }
    let mut extra = json!({});
    let mut messages = Vec::new();
    if s == 3 {
        for (n, field) in ["earnings_error", "next_error"].into_iter().enumerate() {
            if i & (1 << n) != 0 {
                extra[field] = json!("failed");
                messages.push(field);
            }
        }
    }
    let (paid, sum) = if pending {
        (2, [42, 4, 38, 0, 38])
    } else {
        (3, [82, 6, 76, 0, 76])
    };
    let status = json!({"reported":terms,"paid":paid,"orders":3,"sum":sum,
        "authority":false,"dispatch":false,"retry":false,"content":"unchecked","submission":"unproven","funding":"unverified"});
    let anchor = json!([
        revision,
        hash(&to_vec(&("zyme.receipts.1", &ticket, &page))?)
    ]);
    let record = if terms == "paid" {
        json!(hash(&to_vec(&(
            "zyme.confirmed.1",
            &ticket,
            anchor,
            &status
        ))?))
    } else {
        Value::Null
    };
    let conflict = s == 4 && (i == 2 || i == 7);
    let prior = if conflict {
        json!(hash(b"other_record"))
    } else if s == 4 {
        record.clone()
    } else {
        Value::Null
    };
    let fault = match s {
        0 => [0, 1, 2, 7, 0, 1, 2, 0][i],
        1 => [0, 0, 2, 3, 8, 0, 0, 0][i],
        2 => [0, 0, 4, 5, 6, 0, 0, 0][i],
        _ => 0,
    };
    let payout = if pending {
        json!("offered")
    } else {
        page["rows"][1].clone()
    };
    let view = if mismatch || conflict || fault != 0 {
        Value::Null
    } else {
        json!([
            [revision, 3, if pending { 1 } else { 2 }],
            status,
            [
                ["left", page["rows"][0]],
                [middle, payout],
                ["right", page["rows"][0]]
            ],
            messages,
            record
        ])
    };
    Ok(Offer {
        source: json!([["buy", approval], ticket]),
        query: json!({"name":"receipts","arguments":args}),
        page,
        control: json!([fault, extra, prior]),
        view,
    })
}

pub(super) struct Case {
    pub input: Vec<u8>,
    pub spec: Value,
}

impl Case {
    pub(super) fn verify(&self, v: &Value, arm: usize, [ns, rss]: [u64; 2]) -> Result<[u64; 3]> {
        let [calls, pages, out, offsets, peak] = v.as_array().ok_or("close_shape")?.as_slice()
        else {
            return Err("close_shape".into());
        };
        check(*offsets == self.spec[10], "close_quarantine")?;
        if arm > 1 || *calls != self.spec[5][arm] || *pages != self.spec[7] || *out != self.spec[4]
        {
            return Err(format!(
                "close_mismatch/{}/{arm}/{}/{}/{}",
                self.spec[0],
                *calls == self.spec[5][arm],
                *pages == self.spec[7],
                *out == self.spec[4]
            )
            .into());
        }
        Ok([
            ns,
            rss,
            peak.as_u64().filter(|n| *n > 0).ok_or("close_peak")?,
        ])
    }
}

pub(super) fn make(s: usize) -> Result<Case> {
    let host = json!([hash(b""), "buyer"]);
    let rev = hash(&market::paid());
    let data = (0..8)
        .map(|i| item(s, i, &host, &rev))
        .collect::<Result<Vec<_>>>()?;
    let reviews = data.iter().map(|r| &r.source).collect::<Vec<_>>();
    let controls = data.iter().map(|r| &r.control).collect::<Vec<_>>();
    let mut events = Vec::new();
    let mut requests = Vec::new();
    let mut raw = Vec::new();
    let mut answers = Vec::new();
    for n in 0..96 {
        let i = (n + n / 8) % 8;
        let cut = ["before_append", "after_append", "after_commit", "unknown"][n / 8 % 4];
        events.push(json!([i, ["buy", cut, null]]));
        let d = &data[i];
        requests.push(&d.query);
        raw.push(hash(&to_vec(&d.page)?));
        answers.push(hash(&to_vec(&d.view)?));
    }
    let input = to_vec(&(73, s, (&host, &rev), reviews, &events, controls))?;
    let passes = if s >= 4 { 2 } else { 1 };
    let calls = |count: usize| -> Result<Value> {
        let b = to_vec(&requests[..count])?;
        Ok(json!([count * passes, b.len() * passes, hash(&b)]))
    };
    let held = data.iter().filter(|d| d.view.is_null()).count();
    check(input.len() <= 1 << 18 && held < 8, "close_input")?;
    let size = market::paid().len();
    let offsets = (s == 5).then_some([[0, size], [1, size - 1]]);
    let spec = json!([
        IDS[s],
        events.len(),
        input.len(),
        hash(&input),
        hash(&to_vec(&answers)?),
        [calls(96)?, calls(8)?],
        rev,
        hash(&to_vec(&raw)?),
        held,
        passes,
        offsets
    ]);
    Ok(Case { input, spec })
}
