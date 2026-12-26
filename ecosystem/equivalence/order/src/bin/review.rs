#[path = "../../page.rs"]
mod page;
#[path = "../../review_decode.rs"]
mod wire;

use deals::{Ledger, Phase, Place};
use lines::Store;
use needs::{Document, Statement};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    process::ExitCode,
};
use wire::{Call, LIMIT, SPEC};
use wtn_zyme::{Agent, Fault, Kernel, compile};

type Reply = Result<String, String>;
type R<T> = Result<T, Fault>;

struct Market {
    needs: Store<Document>,
    deals: Store<Ledger>,
    pins: [String; 2],
    last: Option<(String, String)>,
}

fn document_error(mut error: String) -> String {
    static PARTS: std::sync::OnceLock<[String; 2]> = std::sync::OnceLock::new();
    let [undefined, hint] = PARTS.get_or_init(|| {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let parts: [Vec<u8>; 2] = serde_json::from_value(spec["suffix"].clone()).unwrap();
        parts.map(|b| String::from_utf8(b).unwrap())
    });
    if let Some((prefix, _)) = error.split_once(undefined)
        && let Some((_, product)) = prefix
            .split_whitespace()
            .last()
            .and_then(|id| id.rsplit_once('.'))
    {
        error.push_str(&format!("{hint}{product}"))
    }
    error
}

fn occupied(doc: &Document, name: &str) -> bool {
    doc.get(name, |_, _| ()).is_some()
}

fn reason(doc: &Document, id: &str, who: &str, text: &str) -> Reply {
    let name = needs::names(&format!("{id}.{who}"))
        .take(65536)
        .find(|s| !occupied(doc, s))
        .ok_or_else(String::new)?;
    let (stem, product) = id.rsplit_once('.').unwrap_or((id, ""));
    let need = stem
        .rsplit_once('.')
        .and_then(|(a, n)| n.parse::<u64>().ok().map(|_| a))
        .unwrap_or(stem);
    let from = [need, product]
        .into_iter()
        .filter(|key| occupied(doc, key))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Ok(wire::context(&name, who, &from, text))
}

fn praise(
    doc: &Document,
    ledger: &Ledger,
    product: &Statement,
    score: &mut Kernel<'_>,
) -> Result<Option<Value>, String> {
    let Some(price) = product.cost.filter(|v| *v > 0) else {
        return Ok(None);
    };
    let proof = match product.gives.as_slice() {
        [name] if deals::is_proof(name) => ledger.proof(name).unwrap_or_default(),
        _ => "",
    };
    let against = ledger.failed(product.by, product.name) + u64::from(doc.against(product.name));
    let mut heard = BTreeSet::new();
    let mut totals = [0u64; 7];
    for (_, claim) in ledger.ordered(product.by, product.name) {
        if claim.amount < price || claim.proof != proof || !heard.insert(claim.payer.clone()) {
            continue;
        }
        let paid = u64::from(claim.phase == Phase::Paid);
        let opposed = u64::from(doc.says(&claim.payer, product.name) == Some(false));
        let result = score
            .apply(&[totals[0], totals[1], against, paid, opposed])
            .map_err(|_| String::new())?;
        totals.copy_from_slice(result);
        if totals[2] != 0 {
            break;
        }
    }
    let count = totals[3] as i64 - totals[4] as i64;
    Ok(Some(
        json!({"count":count,"buyers":totals[5],"or_more":totals[6]!=0}),
    ))
}

fn value(ledger: &Ledger, who: &str) -> u64 {
    ledger.purse(&Place::Person(who.into())).sum()
}

impl Market {
    fn open(root: &std::path::Path, pins: [String; 2]) -> R<Self> {
        let err = |_| (11, 0);
        let tmp = env::temp_dir().canonicalize().map_err(err)?;
        if root.parent() != Some(tmp.as_path())
            || !root
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("zyme-review-"))
            || root.metadata().map_err(err)?.mode() & 0o077 != 0
        {
            return Err((18, 0));
        }
        let cache = root.join("cache");
        let present = match cache.symlink_metadata() {
            Ok(info) if info.is_dir() && info.mode() & 0o077 == 0 => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            _ => return Err((18, 0)),
        };
        if fs::read_dir(root).map_err(err)?.count() != 2 + usize::from(present) {
            return Err((18, 0));
        }
        let paths = [root.join("market.needs"), root.join("market.deals")];
        for path in &paths {
            let meta = path.symlink_metadata().map_err(err)?;
            if !meta.is_file()
                || meta.nlink() != 1
                || meta.mode() & 0o077 != 0
                || meta.len() > LIMIT as u64
            {
                return Err((18, 0));
            }
        }
        let mut needs = Store::with_keys(paths[0].to_str().ok_or((11, 0))?, root.join("keys"));
        let mut deals = Store::with_keys(paths[1].to_str().ok_or((11, 0))?, root.join("keys"));
        if !present {
            needs = needs.with_cache(cache.clone());
            deals = deals.with_cache(cache);
        }
        let mut market = Self {
            needs,
            deals,
            pins,
            last: None,
        };
        market.validate().map_err(|_| (31, 0))?;
        Ok(market)
    }

    fn validate(&mut self) -> Result<(), String> {
        if self.needs.read_versioned()?.1 != self.pins[0]
            || self.deals.read_versioned()?.1 != self.pins[1]
        {
            return Err(String::new());
        }
        Ok(())
    }

    fn deal(&mut self, line: &str) -> Reply {
        let mut parts = line.split_whitespace();
        if matches!(parts.next(), Some("clear" | "refute")) {
            let id = parts.next().ok_or_else(String::new)?;
            let judge = parts.next().ok_or_else(String::new)?;
            let doc = self.deals.read()?;
            if let Some(claim) = doc.find(id) {
                let before: BTreeMap<&str, u64> =
                    [judge, &claim.payer, &claim.by, &claim.disputed_by]
                        .into_iter()
                        .map(|p| (p, value(doc, p)))
                        .collect();
                let (pin, receipt) = self.deals.add_at_with(line, &self.pins[1], |ledger| {
                    let gets: BTreeMap<_, _> = before
                        .into_iter()
                        .filter_map(|(p, old)| {
                            value(ledger, p)
                                .checked_sub(old)
                                .filter(|v| *v > 0)
                                .map(|delta| (p, delta))
                        })
                        .collect();
                    let next = match ledger.find(id).map(|v| v.phase) {
                        Some(Phase::Disputed) => "another_judge",
                        Some(Phase::Refuted) => "not_paid",
                        _ => "paid_later",
                    };
                    json!({"added":1,"by":claim.by,"gets":gets,"claim":next}).to_string()
                })?;
                self.pins[1] = pin;
                return Ok(receipt);
            }
        }
        self.pins[1] = self.deals.add_at(line, &self.pins[1])?;
        Ok(json!({"added":1}).to_string())
    }

    fn note(&mut self, line: &str) -> Reply {
        self.pins[0] = self
            .needs
            .add_at(line, &self.pins[0])
            .map_err(document_error)?;
        Ok(json!({"added":1}).to_string())
    }

    fn why(&mut self, id: &str, score: &mut Kernel<'_>) -> Reply {
        if let Some((key, row)) = &self.last
            && key == id
        {
            return Ok(row.clone());
        }
        let answer = match needs::TOOL.data(&mut self.needs, "why", id) {
            Err(missing) => {
                return deals::TOOL
                    .data(&mut self.deals, "claim", id)
                    .map_err(|_| missing);
            }
            Ok(row) => row,
        };
        let doc = self.needs.read()?;
        let ledger = self.deals.read()?;
        let count = doc
            .get(id, |s, _| praise(doc, ledger, s, score))
            .transpose()?
            .flatten();
        let Some(praise) = count else {
            return Ok(answer);
        };
        let mut result: Value = serde_json::from_str(&answer).map_err(|_| String::new())?;
        result["praise"] = praise;
        let row = result.to_string();
        if row.len() <= 16384 {
            self.last = Some((id.to_owned(), row.clone()));
        }
        Ok(row)
    }

    fn record(&mut self, deal: &str, context: &str) -> Reply {
        self.deal(deal)?;
        self.note(context).map_err(|_| String::new())?;
        Ok(json!({"added":2}).to_string())
    }

    fn execute(&mut self, call: Call, score: &mut Kernel<'_>) -> Reply {
        if matches!(call, Call::Deal(_) | Call::Dispute(..) | Call::Note(_)) {
            self.last = None
        }
        match call {
            Call::Deal(line) => self.deal(&line),
            Call::Note(line) => self.note(&line),
            Call::Read(verb, args) => deals::TOOL.data(&mut self.deals, verb, &args),
            Call::Lookup(verb, args) => needs::TOOL.data(&mut self.needs, verb, &args),
            Call::Why(id) => self.why(&id, score),
            Call::Dispute(line, id, who, text) => {
                let context = reason(self.needs.read()?, &id, &who, &text)?;
                needs::TOOL.ask(&mut self.needs, "diff", &context)?;
                self.validate().map_err(|_| String::new())?;
                self.record(&line, &context)
            }
        }
    }
}

fn code(raw: &[u8]) -> R<Vec<u8>> {
    let mut spec: Value = serde_json::from_slice(raw).map_err(|_| (27, 0))?;
    serde_json::from_value(spec["code"].take()).map_err(|_| (27, 0))
}

fn run(input: &[u8], out: &mut impl Write) -> R<()> {
    let batch = wire::batch(input, &mut Agent::certified()?)?;
    let policy = compile(&code(include_bytes!("../../../then.json"))?)?;
    let scoring = compile(&code(SPEC)?)?;
    let mut guard = policy.kernel()?;
    let mut score = scoring.kernel()?;
    if score.width() != 7 {
        return Err((31, 0));
    }
    let root = env::current_dir().map_err(|_| (11, 0))?;
    let mut market = Market::open(&root, batch.pins)?;
    let mut previous = 0;
    for (i, (conditional, call)) in batch.calls.into_iter().enumerate() {
        let result = if guard.apply(&[conditional, previous])?[0] != 0 {
            market.execute(call, &mut score)
        } else {
            Err(json!({"error":"previous_call_failed"}).to_string())
        };
        if result.as_ref().is_err_and(|e| {
            e.is_empty()
                || e.starts_with("ledger_changed:")
                || e.contains("written but")
                || e.contains("revision uncertain")
        }) {
            return Err((21, i));
        }
        market.validate().map_err(|_| (21, i))?;
        previous = u64::from(result.is_ok());
        writeln!(out, "{}", lines::line(result)).map_err(|_| (21, i))?
    }
    out.flush().map_err(|_| (21, 0))
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args == ["52"] {
        return page::serve();
    }
    if args != ["3"] {
        return ExitCode::from(12);
    }
    let mut data = Vec::new();
    if io::stdin()
        .take(LIMIT as u64)
        .read_to_end(&mut data)
        .is_err()
        || data.len() >= LIMIT
    {
        return ExitCode::from(4);
    }
    match run(&data, &mut io::BufWriter::new(io::stdout().lock())) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    #[test]
    fn stale_after_preflight() {
        let root = env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("zyme-review-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let needs = root.join("market.needs");
        let deals = root.join("market.deals");
        let seed = b"deposit a 200\ndeposit b 200\noffer k a 10 b\nclaim k b\n";
        for (path, content) in [(&needs, b"".as_slice()), (&deals, seed.as_slice())] {
            fs::File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                .unwrap()
                .write_all(content)
                .unwrap()
        }
        let pins = [deals::hash(b""), deals::hash(seed)];
        let mut market = Market::open(&root, pins.clone()).unwrap();
        let context = reason(market.needs.read().unwrap(), "k", "a", "x").unwrap();
        needs::TOOL
            .ask(&mut market.needs, "diff", &context)
            .unwrap();
        market.validate().unwrap();
        let other = b"context r by b \"y\"\n";
        fs::write(&needs, other).unwrap();
        let result = market.record("dispute k a", &context);
        assert_eq!(result, Err(String::new()));
        assert_eq!(fs::read(&needs).unwrap(), other);
        assert_eq!(
            fs::read(&deals).unwrap(),
            [seed.as_slice(), b"dispute k a\n"].concat()
        );
        assert!(matches!(Market::open(&root, pins), Err((31, 0))));
        fs::remove_dir_all(root).unwrap()
    }
}
