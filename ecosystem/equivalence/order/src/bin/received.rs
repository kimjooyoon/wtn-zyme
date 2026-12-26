use deals::{Ledger, Phase};
use lines::Store;
use needs::Document;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    process::ExitCode,
};
use wtn_zyme::{Fault, Kernel, Plan, compile};

#[path = "received/bound.rs"]
mod bound;
#[path = "received/confirm.rs"]
mod confirm;
#[path = "received/earn.rs"]
mod earn;
#[path = "received/edge.rs"]
mod edge;
#[path = "received/inspect.rs"]
mod inspect;
#[path = "received/matching.rs"]
mod matching;
#[path = "received/pages.rs"]
mod pages;
#[path = "received/purchase.rs"]
mod purchase;
#[path = "received/reuse.rs"]
mod reuse;

const SPEC: &[u8] = include_bytes!("../../received.json");
const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/13"));
const HOST: &[u8] = include_bytes!("../../../question.json");
const FRAME: usize = 65536;
type R<T> = Result<T, Fault>;

struct Frame<'a> {
    version: u8,
    versions: [String; 2],
    n: usize,
    data: &'a [u8],
}

struct Query<'a> {
    versions: [String; 2],
    ids: Vec<(u64, u8, &'a str)>,
}

fn take<'a>(data: &mut &'a [u8], size: usize) -> R<&'a [u8]> {
    let (part, rest) = data.split_at_checked(size).ok_or((27, 0))?;
    *data = rest;
    Ok(part)
}

fn length(data: &mut &[u8]) -> R<usize> {
    let bytes = take(data, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
}

fn envelope(bytes: &[u8]) -> R<Frame<'_>> {
    if bytes.len() > FRAME {
        return Err((4, 0));
    }
    let (head, mut data) = bytes.split_first_chunk::<12>().ok_or((27, 0))?;
    let spec = match head[6] {
        13 => SPEC,
        14 => inspect::SPEC,
        15 => earn::SPEC,
        16 => earn::cost::SPEC,
        17 => edge::SPEC,
        18 => matching::SPEC,
        19 => reuse::SPEC,
        20 => pages::SPEC,
        21 => purchase::SPEC,
        22 => confirm::SPEC,
        23 => confirm::span::SPEC,
        24 => confirm::follow::SPEC,
        25 => confirm::follow::sequence::SPEC,
        26 => confirm::approved::SPEC,
        _ => return Err((27, 0)),
    };
    if head[..4] != ((data.len() + 8) as u32).to_le_bytes()
        || head[4..8] != [0x93, 3, head[6], 0xc6]
        || head[8..] != (data.len() as u32).to_be_bytes()
    {
        return Err((27, 0));
    }
    if lines::to_hex(take(&mut data, 32)?) != deals::hash(spec) {
        return Err((31, 2));
    }
    let versions = [
        lines::to_hex(take(&mut data, 32)?),
        lines::to_hex(take(&mut data, 32)?),
    ];
    let n = length(&mut data)?;
    if !(1..=128).contains(&n) {
        return Err((4, 0));
    }
    Ok(Frame {
        version: head[6],
        versions,
        n,
        data,
    })
}

fn decode(frame: Frame<'_>) -> R<Query<'_>> {
    let Frame {
        version,
        versions,
        n,
        mut data,
    } = frame;
    let mut ids = Vec::with_capacity(n);
    for i in 0..n {
        let call = u64::from_le_bytes(take(&mut data, 8)?.try_into().map_err(|_| (27, i))?);
        if !(1..1 << 53).contains(&call) || ids.iter().any(|(seen, _, _)| *seen == call) {
            return Err((26, i));
        }
        let op = if version == 13 {
            0
        } else {
            take(&mut data, 1)?[0]
        };
        if op > 2 {
            return Err((26, i));
        }
        let len = length(&mut data)?;
        if !(1..=500).contains(&len) {
            return Err((26, i));
        }
        let id = str::from_utf8(take(&mut data, len)?).map_err(|_| (26, i))?;
        lines::events::name(id, 500).map_err(|_| (26, i))?;
        ids.push((call, op, id));
    }
    if !data.is_empty() {
        return Err((27, n));
    }
    Ok(Query { versions, ids })
}

struct Scope {
    needs: Store<Document>,
    deals: Store<Ledger>,
    bound: Option<bound::Binding>,
}

impl Scope {
    fn open(bound: bool) -> R<Self> {
        let err = |_| (18, 0);
        let root = env::current_dir().map_err(err)?;
        let tmp = env::temp_dir().canonicalize().map_err(err)?;
        if root.parent() != Some(&tmp)
            || !root
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"zyme-received-"))
            || root.metadata().map_err(err)?.mode() & 0o077 != 0
        {
            return Err((18, 0));
        }
        if bound {
            return bound::Binding::inherited(root);
        }
        if fs::read_dir(&root).map_err(err)?.count() != 2 {
            return Err((18, 0));
        }
        for name in ["market.needs", "market.deals"] {
            let meta = root.join(name).symlink_metadata().map_err(err)?;
            if !meta.is_file()
                || meta.mode() & 0o077 != 0
                || meta.nlink() != 1
                || meta.len() > 1 << 24
            {
                return Err((18, 0));
            }
        }
        Ok(Self {
            needs: Store::with_keys("market.needs", root.join("keys")),
            deals: Store::with_keys("market.deals", root.join("keys")),
            bound: None,
        })
    }

    fn snapshot(&mut self, versions: &[String; 2]) -> R<(&Document, &Ledger)> {
        if let Some(bound) = &self.bound {
            bound.check()?;
        }
        let (needs, a) = self.needs.read_versioned().map_err(|_| (11, 0))?;
        if versions[0] != a {
            return Err((31, 0));
        }
        let (deals, b) = self.deals.read_versioned().map_err(|_| (11, 1))?;
        if versions[1] != b {
            return Err((31, 1));
        }
        if let Some(bound) = &self.bound {
            bound.check()?;
        }
        Ok((needs, deals))
    }

    fn paired<T>(
        &mut self,
        pins: &[String; 2],
        read: impl FnOnce(&Document, &Ledger) -> R<T>,
    ) -> R<T> {
        let (needs, deals) = self.snapshot(pins)?;
        let result = read(needs, deals)?;
        self.snapshot(pins)?;
        Ok(result)
    }
}

fn policy(spec: &Value, bytes: &[u8], inputs: usize, outputs: usize) -> R<Plan> {
    if deals::hash(bytes) != spec["code"] {
        return Err((31, 2));
    }
    let plan = compile(bytes)?;
    if plan.arity() != inputs
        || !plan.reads().is_empty()
        || plan.effects() != 0
        || plan.kernel()?.width() != outputs
    {
        return Err((26, 0));
    }
    Ok(plan)
}

fn actor() -> R<(String, u8)> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let (channel, index, bound) = match args.as_slice() {
        [channel, index] => (channel, index, 0),
        [channel, index, mode] if mode == "1" => (channel, index, 1),
        [channel, index, mode] if mode == "2" => (channel, index, 2),
        [channel, index, mode] if mode == "3" => (channel, index, 3),
        _ => return Err((18, 0)),
    };
    let index = index
        .to_str()
        .and_then(|n| n.parse::<u16>().ok())
        .ok_or((18, 0))?;
    if channel != "3" || !(1..=4).contains(&index) {
        return Err((18, 0));
    }
    let host: Value = serde_json::from_slice(HOST).map_err(|_| (27, 0))?;
    host["actors"][usize::from(index)]
        .as_str()
        .map(|actor| (actor.to_owned(), bound))
        .ok_or((18, 0))
}

struct Reader<'a> {
    needs: &'a Document,
    deals: &'a Ledger,
    actor: &'a str,
    kernel: Kernel<'a>,
    labels: [String; 7],
    errors: [String; 2],
}

fn receipt(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !plain.is_empty() {
            plain.push(' ');
        }
        plain.push_str(word);
    }
    format!("demand-{}", deals::hash(plain.to_lowercase().as_bytes()))
}

impl Reader<'_> {
    fn row(&mut self, id: &str) -> R<Value> {
        let mut inputs = [0u64; 10];
        let mut key = String::new();
        let mut payer = String::new();
        self.needs.get(id, |s, _| {
            if !matches!(s.kind, "complaint" | "need")
                || s.text.trim().is_empty()
                || s.text.starts_with('~')
            {
                return;
            }
            inputs[0] = 1;
            if s.by != self.actor {
                return;
            }
            inputs[1] = 1;
            inputs[2] = s.retracted.into();
            key = receipt(s.text);
            if let Some(c) = self.deals.find(&key) {
                inputs[3..].copy_from_slice(&[
                    1,
                    u64::from(c.phase == Phase::Given),
                    u64::from(!c.payer.is_empty()),
                    u64::from(!c.by.is_empty()),
                    u64::from(c.payer != c.by),
                    u64::from(c.by.as_str() == s.by),
                    c.amount,
                ]);
                payer = c.payer.to_string();
            }
        });
        let &[status, gross, fee, net] = self.kernel.apply(&inputs)? else {
            return Err((26, 0));
        };
        if status < 2 {
            return Ok(json!({
                "isError":true,"content":[{"type":"text","text":self.errors[status as usize]}]
            }));
        }
        if inputs[1] == 0 || status > 6 {
            return Err((18, 0));
        }
        let mut data = json!({
            "author":self.actor,"id":id,"scope":"text","receipt":key,
            "retracted":inputs[2]!=0,"status":self.labels[status as usize]
        });
        if status == 6 {
            data["sponsor"] = payer.into();
            data["gross"] = gross.into();
            data["fee"] = fee.into();
            data["net"] = net.into();
        }
        Ok(json!({"content":[],"structuredContent":data}))
    }
}

fn run(input: &[u8], caller: String, bound: bool) -> R<Vec<u8>> {
    let frame = envelope(input)?;
    if matches!(frame.version, 24 | 25) {
        return Err((27, 0));
    }
    if matches!(frame.version, 15..=23 | 26) {
        if !bound {
            return Err((18, 0));
        }
        if matches!(frame.version, 22 | 23 | 26) {
            return confirm::run(frame, &caller);
        }
        if frame.version == 21 {
            return purchase::run(frame, &caller);
        }
        if frame.version == 20 {
            return pages::run(frame, &caller);
        }
        if frame.version == 19 {
            return reuse::run(frame, &caller, input);
        }
        if frame.version == 18 {
            return matching::run(frame, &caller);
        }
        return earn::run(frame, &caller);
    }
    let request = decode(frame)?;
    if bound && input[6] != 14 {
        return Err((18, 0));
    }
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["host"][1] != deals::hash(HOST) {
        return Err((31, 2));
    }
    let plan = request
        .ids
        .iter()
        .any(|(_, op, _)| *op == 0)
        .then(|| policy(&spec, CODE, 10, 4))
        .transpose()?;
    let inspect = (input[6] == 14).then(inspect::Policy::load).transpose()?;
    let mut scope = Scope::open(bound)?;
    scope.paired(&request.versions, |needs, deals| {
        let mut reader = plan
            .as_ref()
            .map(|plan| -> R<_> {
                let raw: [Vec<u8>; 2] =
                    serde_json::from_value(spec["errors"].take()).map_err(|_| (27, 0))?;
                let [a, b] = raw.map(String::from_utf8);
                Ok(Reader {
                    needs,
                    deals,
                    actor: &caller,
                    kernel: plan.kernel()?,
                    labels: serde_json::from_value(spec["status"].take()).map_err(|_| (27, 0))?,
                    errors: [a.map_err(|_| (27, 0))?, b.map_err(|_| (27, 0))?],
                })
            })
            .transpose()?;
        let mut delivery = inspect
            .as_ref()
            .map(|p| p.reader(deals, &caller))
            .transpose()?;
        let mut reply = Vec::new();
        for (i, (call, op, id)) in request.ids.into_iter().enumerate() {
            let result = if op == 0 {
                reader.as_mut().ok_or((26, i))?.row(id)?
            } else {
                delivery.as_mut().ok_or((26, i))?.row(op, id, i)?
            };
            respond(&mut reply, call, &result, i)?;
        }
        Ok(reply)
    })
}

fn respond(reply: &mut Vec<u8>, call: u64, result: &Value, i: usize) -> R<()> {
    #[derive(serde::Serialize)]
    struct Response<'a> {
        id: u64,
        jsonrpc: &'static str,
        result: &'a Value,
    }
    let data = Response {
        id: call,
        jsonrpc: "2.0",
        result,
    };
    serde_json::to_writer(&mut *reply, &data).map_err(|_| (27, i))?;
    reply.push(b'\n');
    if reply.len() > 1 << 18 {
        return Err((4, i));
    }
    Ok(())
}

fn execute() -> R<()> {
    let (caller, transport) = actor()?;
    if matches!(transport, 2 | 3) {
        return confirm::follow::serve(
            &caller,
            io::stdin().lock(),
            io::stdout().lock(),
            transport == 3,
        );
    }
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take(FRAME as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| (27, 0))?;
    let output = run(&bytes, caller, transport == 1)?;
    io::stdout().lock().write_all(&output).map_err(|_| (21, 0))
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, at)) => {
            eprintln!("[-1,{code},{at}]");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_bytes() {
        let mut agent = wtn_zyme::Agent::certified().unwrap();
        for (data, code, inputs, outputs) in [
            (SPEC, CODE, 10, 4),
            (inspect::SPEC, inspect::CODE, 7, 7),
            (earn::SPEC, earn::CODE, 10, 8),
            (earn::cost::SPEC, earn::cost::CODE, 5, 4),
            (edge::SPEC, edge::CODE, 4, 5),
            (matching::SPEC, matching::CODE, 9, 6),
            (reuse::SPEC, reuse::CODE, 11, 9),
            (pages::SPEC, pages::CODE, 7, 4),
            (purchase::SPEC, purchase::CODE, 6, 8),
            (confirm::SPEC, confirm::CODE, 12, 2),
            (confirm::follow::SPEC, confirm::follow::CODE, 7, 2),
            (
                confirm::follow::sequence::SPEC,
                confirm::follow::sequence::CODE,
                5,
                3,
            ),
        ] {
            let spec: Value = serde_json::from_slice(data).unwrap();
            let packet = agent.request(&json!([19, spec["dag"]])).unwrap();
            assert_eq!(packet, json!([19, code, inputs, [], 0, []]));
            let plan = policy(&spec, code, inputs, outputs).unwrap();
            assert_eq!(
                agent.request(&json!([4, code])).unwrap(),
                json!([4, plan.graph()])
            );
            assert_eq!(
                agent.request(&json!([12, code])).unwrap(),
                json!([12, plan.artifact()])
            );
            let mut corrupt = code.to_vec();
            for i in 0..corrupt.len() {
                corrupt[i] ^= 1;
                assert_eq!(
                    policy(&spec, &corrupt, inputs, outputs).err(),
                    Some((31, 2))
                );
                corrupt[i] ^= 1;
            }
            assert_eq!(
                policy(&spec, code, inputs + 1, outputs).err(),
                Some((26, 0))
            );
            assert_eq!(
                policy(&spec, code, inputs, outputs + 1).err(),
                Some((26, 0))
            );
        }
    }

    #[test]
    fn stale_before_publish() {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let tmp = env::temp_dir().join(format!("zyme-received-test-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&tmp).unwrap();
        let paths = [tmp.join("market.needs"), tmp.join("market.deals")];
        let keys = tmp.join("keys");
        let mut files = paths.each_ref().map(|p| {
            fs::OpenOptions::new()
                .create_new(true)
                .append(true)
                .mode(0o600)
                .open(p)
                .unwrap()
        });
        let mut scope = Scope {
            needs: Store::with_keys(paths[0].to_str().unwrap(), keys.clone()),
            deals: Store::with_keys(paths[1].to_str().unwrap(), keys),
            bound: None,
        };
        let mut pins = [deals::hash(b""), deals::hash(b"")];
        for (index, line) in [
            b"complaint ocr1 by mina \"Read Tax\"\n".as_slice(),
            b"deposit pool 1000\n",
        ]
        .iter()
        .enumerate()
        {
            let rejected = scope.paired(&pins, |_, _| {
                files[index].write_all(line).unwrap();
                Ok(vec![0u8; 64])
            });
            assert_eq!(rejected, Err((31, index)));
            pins[index] = deals::hash(line);
            scope.paired(&pins, |_, _| Ok(())).unwrap();
        }
        drop(scope);
        drop(files);
        fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn projection() {
        let plan = policy(&serde_json::from_slice(SPEC).unwrap(), CODE, 10, 4).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for mask in 0u64..512 {
            let mut inputs = [0; 10];
            for (i, value) in inputs[..9].iter_mut().enumerate() {
                *value = mask >> i & 1;
            }
            for n in [
                0,
                1,
                2,
                19,
                20,
                21,
                39,
                40,
                41,
                999_999_999,
                1_000_000_000,
                u64::MAX,
            ] {
                inputs[9] = n;
                let fee = n.div_ceil(20);
                let expected = match inputs {
                    [0, ..] => 0,
                    [_, 0, ..] => 1,
                    [_, _, r, 0, ..] => 2 + r,
                    [_, _, _, 1, 1, 1, 1, 1, by, _] if n > fee => 5 + by,
                    _ => 4,
                };
                let answer = if expected == 6 {
                    [6, n, fee, n - fee]
                } else {
                    [expected, 0, 0, 0]
                };
                assert_eq!(kernel.apply(&inputs).unwrap(), answer);
            }
        }
    }
}
