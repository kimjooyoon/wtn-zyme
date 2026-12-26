use super::*;

#[path = "anchor.rs"]
mod anchor;
#[path = "follow_check.rs"]
pub(crate) mod follow;
#[path = "span_check.rs"]
pub(crate) mod span;

const CONFIG: &[u8] = include_bytes!("../../../received.confirm.cases.json");
const POLICY: &[u8] = include_bytes!("../../../received.confirm.json");
const LINKS: &str = "io.github.kimjooyoon/links";

#[derive(Default)]
pub(super) struct Approval {
    seed: Seed,
    args: Value,
    buy: Value,
    anchor: Option<anchor::Anchor>,
}

impl Approval {
    pub(super) fn quote(
        &mut self,
        market: &Market<'_>,
        root: &Root,
        limit: u64,
        buyer: &str,
        need: &str,
    ) -> Value {
        let mut calls = lines(&rpc([(1, "quote", json!({"need":need}))]));
        calls[2]["params"]["_meta"][LINKS] = true.into();
        let mut bytes = Vec::new();
        for message in calls {
            serde_json::to_writer(&mut bytes, &message).unwrap();
            bytes.push(b'\n');
        }
        let out = limited(market, root, limit, buyer, &bytes);
        let mut rows = lines(body(&out));
        assert_eq!(rows.len(), 1);
        let row = rows.pop().unwrap();
        let links = &row["result"]["_meta"][LINKS]["_links"];
        let review = &links["review"];
        let verify = &links["verify_purchase"];
        assert_eq!(review["params"]["name"], "buy");
        assert_eq!(review["requires_review"], true);
        assert_eq!(verify["params"]["name"], "receipts");
        assert_eq!(verify["save_before"], "buy");
        assert_eq!(verify["retry_payment"], false);
        assert_eq!(
            verify["fields"],
            json!([{"path":"/params/arguments/purchase/offers","from_result":"/structuredContent/offers","type":"array","required":true}])
        );
        let details = &row["result"]["structuredContent"];
        let mut args = verify["params"]["arguments"].clone();
        let proof = &mut args["purchase"];
        assert_eq!(proof["v"], 1);
        assert_eq!(proof["quote_id"], details["quote_id"]);
        assert_eq!(proof["free"], details["spend"]["free"]);
        proof["offers"] = details["offers"].clone();
        self.anchor = Some(anchor::Anchor::save(&args).unwrap());
        self.seed = root.read();
        self.args = args;
        self.buy = review["params"]["arguments"].clone();
        checked(row)
    }

    pub(super) fn submit(
        &self,
        market: &Market<'_>,
        room: &Root,
        limit: u64,
        buyer: &str,
        expected: Value,
    ) {
        assert_eq!(room.read(), self.seed);
        assert_eq!(self.buy, expected);
        drop(limited(
            market,
            room,
            limit,
            buyer,
            &rpc([(1, "buy", expected)]),
        ));
    }
}

fn binary(hex: &str) -> [u8; 32] {
    assert_eq!(hex.len(), 64);
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

fn wrap22(data: &[u8]) -> Vec<u8> {
    let mut wire = wrap(data);
    wire[6] = 22;
    wire
}

fn term(host: &Value, keys: &[&str], line: &str) -> Option<Vec<u8>> {
    let mut parts = line.split(' ');
    if parts.next()? != "offer" {
        return None;
    }
    let key = parts.next()?;
    let slot = keys.iter().position(|&k| k == key)?;
    let actors = host["actors"].as_array()?;
    let role = |s: &str| {
        actors
            .iter()
            .position(|v| v == s)
            .and_then(|i| u8::try_from(i).ok())
    };
    let payer = role(parts.next()?)?;
    let text = parts.next()?;
    let amount = text.parse::<u64>().ok()?;
    if amount.to_string() != text {
        return None;
    }
    let maker = role(parts.next()?)?;
    let (tag, suffix) = match parts.next() {
        Some(s) => {
            let (kind, digest) = s.split_once('-')?;
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return None;
            }
            let tag = match kind {
                "sha256" => 2,
                "check" => 3,
                _ => return None,
            };
            (tag, binary(digest).to_vec())
        }
        None => (1, vec![]),
    };
    if parts.next().is_some() {
        return None;
    }
    let mut wire = vec![tag, slot as u8, payer, maker];
    wire.extend(amount.to_le_bytes());
    wire.extend(suffix);
    Some(wire)
}

include!("confirm_check/request.rs");
include!("confirm_check/scenarios.rs");
include!("confirm_check/guards.rs");
fn peers(market: &Market<'_>, seed: &Seed, base: Request<'_>) -> Value {
    let request = rpc([(1, "receipts", base.args.clone())]);
    let buyer = market.lab.actor(base.actor);
    let mut hashes = Vec::new();
    for older in [market.lab.wtn.as_path(), market.linked] {
        let root = Root::new(seed);
        let out = root.query(older, &[".", "mcp", "--ledger-buyer", buyer, "0"], &request);
        let records = lines(body(&out));
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["error"]["code"], -32602);
        assert_eq!(&root.read(), seed);
        hashes.push(deals::hash(body(&out)));
    }
    let current = &market.pinned.as_ref().unwrap().0;
    for (pinned, why) in [(false, "market_unverified"), (true, "identity_required")] {
        let root = Root::new(seed);
        let output = if pinned {
            held(
                &root,
                current,
                &[".", "mcp", "--market-fds", "8", "9"],
                &request,
            )
        } else {
            root.query(
                current,
                &[".", "mcp", "--ledger-buyer", buyer, "0"],
                &request,
            )
        };
        let p = checked(lines(body(&output)).remove(0));
        assert_eq!(p["purchase"]["payment"], "unknown");
        assert_eq!(p["purchase"]["reason"], why);
        assert_eq!(p["purchase"]["retry_payment"], false);
        assert_eq!(&root.read(), seed);
        hashes.push(deals::hash(body(&output)));
    }
    json!(deals::hash(&serde_json::to_vec(&hashes).unwrap()))
}
