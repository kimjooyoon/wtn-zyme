use super::{Result, Value, check, hash, json, octets};
use octets::retained::Observation;
use wtn_zyme::Agent;
mod pages;

const IDS: [usize; 4] = [2, 1, 1, 3];
const FIRST: [usize; 3] = [1, 0, 3];

fn add(jobs: &mut Vec<Value>, op: &str, args: Value, want: Value) {
    jobs.push(json!({"op":op,"args":args,"want":want,"valid":true}));
}

fn slot(items: &Value, i: usize) -> Option<usize> {
    let v = &items[i];
    (!v.is_null()).then(|| v.as_u64().map_or(i, |x| x as usize))
}

fn shown(items: &Value, i: usize) -> bool {
    !items[i].is_null()
}

fn grants(jobs: &mut Vec<Value>, o: &Observation) -> Result<(Value, Value)> {
    let at = o.host;
    let actor = at[2];
    let mut head = at;
    head[3] += 1;
    let mut changed = head;
    changed[2] = (actor + 1) % 5;
    let orders = [
        [2, 0, 2, 3, 1, 0],
        [1, 1, 1, 3, 1, 0],
        [1, 1, 1, 3, 1, 0],
        [3, 0, 1, 3, 2, 1],
    ];
    let edges = |valid: bool| {
        if actor == 2 && valid {
            json!([[1, 4, 1, 1, 2, 1]])
        } else {
            json!([])
        }
    };
    let pinned = edges(o.prior);
    let live = edges(o.live);
    let party = |i: usize| actor == orders[i][2] || actor == orders[i][3];
    let mut groups: [Vec<usize>; 3] = Default::default();
    let mut paths = vec![];
    let mut lookup = vec![];
    let mut exposed = vec![];
    let mut visible = vec![];
    for i in FIRST {
        let id = IDS[i];
        let a = shown(&o.first, i);
        let b = shown(&o.last, i);
        check(shown(&o.kept, i) == (a && b), "access_intersection")?;
        if a || b {
            visible.push(id);
            exposed.push(json!([id, if id == 3 { "78" } else { "ff" }]));
        }
        let (group, path) = if party(i) {
            (0, json!("party"))
        } else if actor == 0 {
            (2, json!("anonymous"))
        } else if a {
            lookup.push(id);
            (1, json!(["named", 4]))
        } else {
            (1, json!("missing"))
        };
        groups[group].push(id);
        paths.push(json!([id, path]));
    }
    add(
        jobs,
        "reader_scope",
        json!([at]),
        json!((actor != 0).then_some(actor)),
    );
    add(jobs, "reader_parties", json!([at, orders]), json!(groups));
    let inputs = json!([at, orders, pinned]);
    add(jobs, "reader_inputs", inputs.clone(), json!(paths));
    add(jobs, "reader_recheck", inputs, json!([at[3], lookup]));
    let delta = (0..4)
        .map(|i| {
            let status = if party(i) {
                "party"
            } else {
                match (shown(&o.first, i), shown(&o.last, i)) {
                    (true, true) => "both",
                    (false, true) => "future",
                    (true, false) => "revoked",
                    _ => "neither",
                }
            };
            json!([IDS[i], status])
        })
        .collect::<Vec<_>>();
    add(
        jobs,
        "reader_delta",
        json!([at, orders, pinned, head, live]),
        json!(delta),
    );
    for stamp in [head, changed] {
        add(
            jobs,
            "reader_reset",
            json!([at, stamp]),
            json!(stamp != head),
        );
    }
    let scope = json!([at, orders, pinned, head, live, head]);
    let args = json!([at, orders, pinned, head, live, head, visible]);
    let flags = [0, 1, 2, 3].map(|i| shown(&o.kept, i));
    let slots = [0, 1, 2, 3].map(|i| slot(&o.kept, i));
    let review = [0, 1, 2, 3].map(|i| json!([IDS[i], slots[i].filter(|_| i == 3)]));
    let effects = [0, 1, 2, 3].map(|i| {
        let bit = usize::from(flags[i]);
        json!([IDS[i], bit, 15 - bit])
    });
    add(jobs, "reader_seal", args.clone(), json!([true, flags]));
    let mut switched = args.clone();
    switched[5] = json!(changed);
    add(
        jobs,
        "reader_seal",
        switched,
        json!([false, [false, false, false, false]]),
    );
    add(jobs, "reader_slots", args.clone(), json!(slots));
    add(jobs, "reader_review", args.clone(), json!(review));
    let mut mask = args;
    mask.as_array_mut().ok_or("access_mask")?.push(json!(15));
    add(jobs, "reader_effects", mask, json!(effects));
    Ok((scope, json!(exposed)))
}

pub(super) fn append(jobs: &mut Vec<Value>) -> Result<Value> {
    let (retained, observations) = octets::retained::capture()?;
    let mut agent = Agent::open(None).map_err(|_| "access_agent")?;
    let mut rows = vec![];
    let start = jobs.len();
    for o in observations {
        let (scope, exposed) = grants(jobs, &o)?;
        for cap in 1..=o.kept.to_string().len() + 1 {
            let q = json!([64, 108, scope, exposed, cap]);
            let y = agent.request(&q).map_err(|_| "access_preview")?;
            check(
                y == json!([64, 108, pages::prefix(&o.kept, cap)?, false]),
                "access_prefix",
            )?;
            rows.push((q, y));
        }
        let mut head = o.host;
        head[3] += 1;
        for (at, items) in [(o.host, &o.first), (o.host, &o.kept), (head, &o.last)] {
            pages::project(jobs, at, items)?;
        }
        pages::fallback(jobs, &o);
    }
    Ok(
        json!({"proof":hash(super::ACCESS_PROOF.1),"retained":retained,
        "pages":{"digest":hash(&serde_json::to_vec(&rows)?),"calls":rows.len(),"columns":jobs.len()-start,
        "projection":"visible_original_or_null","source":"synthetic_WTN_MCP","page_timed":false}}),
    )
}
