use deals::Ledger;
use lines::Store;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    process::ExitCode,
    str,
};
use wtn_zyme::{Fault, Kernel, compile};

const LIMIT: usize = 1 << 20;
const POSITIONS: usize = 32768;
type Label = Option<&'static str>;

#[derive(Default)]
struct Row {
    legend: Vec<Label>,
    counts: [u64; 12],
    positions: u64,
    groups: u64,
    previous: u64,
    compact: bool,
    spans: Vec<(u16, u8)>,
}

impl Row {
    fn add(
        &mut self,
        program: &mut Kernel<'_>,
        label: Label,
        weight: u64,
        codes: bool,
    ) -> Result<(), ()> {
        if weight == 0 || weight > POSITIONS as u64 - self.positions {
            return Err(());
        }
        let at = match self.legend.iter().position(|s| *s == label) {
            Some(i) => i,
            None if self.legend.len() < self.counts.len() => {
                self.legend.push(label);
                self.legend.len() - 1
            }
            _ => return Err(()),
        };
        let code = at as u64 + 1;
        let fields = [
            self.positions,
            self.groups,
            self.previous,
            code,
            weight,
            self.counts[at],
        ];
        let &[total, groups, count, compact] = program.apply(&fields).map_err(|_| ())? else {
            return Err(());
        };
        if codes {
            if groups > self.groups {
                self.spans.push((total as u16, b'A' + at as u8));
            } else {
                self.spans.last_mut().ok_or(())?.0 = total as u16;
            }
        }
        self.positions = total;
        self.groups = groups;
        self.counts[at] = count;
        self.previous = code;
        self.compact = compact != 0;
        Ok(())
    }

    fn finish(self, op: u8, day: u64) -> Result<Value, ()> {
        if self.positions == 0 {
            return Err(());
        }
        if op == 10 {
            let counts: BTreeMap<_, _> = self
                .legend
                .into_iter()
                .map(|s| s.unwrap_or("missing"))
                .zip(self.counts)
                .collect();
            return Ok(json!({"counts":counts,"day":day}));
        }
        let legend: BTreeMap<_, _> = ('A'..='Z').zip(self.legend).collect();
        if op == 13 && self.compact {
            let (ends, codes): (Vec<u16>, String) = self
                .spans
                .into_iter()
                .map(|(end, ch)| (end, char::from(ch)))
                .unzip();
            Ok(json!({"codes":codes,"day":day,"ends":ends,"legend":legend}))
        } else {
            let mut codes = String::with_capacity(self.positions as usize);
            for (end, ch) in self.spans {
                codes.extend(std::iter::repeat_n(
                    char::from(ch),
                    end as usize - codes.len(),
                ));
            }
            Ok(json!({"codes":codes,"day":day,"legend":legend}))
        }
    }
}

fn valid(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| !c.is_control() && !c.is_whitespace() && c != '#' && c != '"')
}

fn literal(body: &[u8], mut push: impl FnMut(&str, u64) -> Result<(), ()>) -> Result<(), ()> {
    if body.len() > LIMIT || body.contains(&b'\n') {
        return Err(());
    }
    let mut names = str::from_utf8(body).map_err(|_| ())?.split_whitespace();
    let mut id = names.next().ok_or(())?;
    let mut weight = 1;
    for item in names {
        if id == item {
            weight += 1
        } else {
            push(id, weight)?;
            id = item;
            weight = 1;
        }
    }
    push(id, weight)
}

fn weighted(mut body: &[u8], mut push: impl FnMut(&str, u64) -> Result<(), ()>) -> Result<(), ()> {
    let mut budget = LIMIT + 1;
    while !body.is_empty() {
        let (head, tail) = body.split_at_checked(8).ok_or(())?;
        let count = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let (data, tail) = tail.split_at_checked(len).ok_or(())?;
        budget = budget
            .checked_sub((len + 1).checked_mul(count).ok_or(())?)
            .ok_or(())?;
        push(str::from_utf8(data).map_err(|_| ())?, count as u64)?;
        body = tail;
    }
    Ok(())
}

fn read<const N: usize>(input: &mut impl Read) -> Result<[u8; N], Fault> {
    let mut buf = [0; N];
    input.read_exact(&mut buf).map_err(|_| (27, 0))?;
    Ok(buf)
}

fn serve(mut input: impl Read, mut output: impl Write) -> Result<(), Fault> {
    if read::<1>(&mut input)? != [1] {
        return Err((27, 0));
    }
    let n = u16::from_le_bytes(read(&mut input)?) as usize;
    let mut code = vec![0; n];
    input.read_exact(&mut code).map_err(|_| (27, 0))?;
    let spec: Value =
        serde_json::from_str(include_str!("../../phase_stream.json")).map_err(|_| (27, 0))?;
    let refusal_bytes: Vec<u8> =
        serde_json::from_value(spec["fault"].clone()).map_err(|_| (27, 0))?;
    let refusal: Value = serde_json::from_slice(&refusal_bytes).map_err(|_| (27, 0))?;
    if spec["code"] != json!(code) {
        return Err((31, 0));
    }
    let plan = compile(&code)?;
    let mut program = plan.kernel()?;
    let fail = |_| (11, 0);
    let root = env::current_dir().map_err(fail)?;
    let path = root.join("market.deals");
    let meta = fs::symlink_metadata(&path).map_err(fail)?;
    if !root.starts_with(env::temp_dir().canonicalize().map_err(fail)?)
        || !meta.is_file()
        || meta.nlink() != 1
    {
        return Err((18, 0));
    }
    let mut store = Store::<Ledger>::with_keys(path.to_str().ok_or((11, 0))?, path.clone())
        .with_cache(root.join("cache"));
    let doc = store.read().map_err(|_| (10, 0))?;
    let mut phase = doc.phase_labels();
    let mut cache: BTreeMap<String, Label> = BTreeMap::new();
    let mut data = Vec::new();
    let mut left = 1usize << 28;
    let mut index = 0;
    loop {
        let mut op = [0];
        if input.read(&mut op).map_err(fail)? == 0 {
            break;
        }
        let op = op[0];
        let [mode] = read(&mut input)?;
        let len = u32::from_le_bytes(read(&mut input)?) as usize;
        if index >= 4096 || len > LIMIT + POSITIONS * 8 || len > left {
            return Err((4, index));
        }
        if !matches!(op, 10 | 11 | 13) || mode > 1 {
            return Err((27, index));
        }
        left -= len;
        data.resize(len, 0);
        input.read_exact(&mut data).map_err(|_| (27, index))?;
        let mut row = Row::default();
        let push = |id: &str, k: u64| {
            let label = match cache.get(id) {
                Some(&label) => label,
                None => {
                    if !valid(id) {
                        return Err(());
                    }
                    let label = phase(id);
                    if cache.len() < 64 && id.len() <= 64 {
                        cache.insert(id.to_string(), label);
                    }
                    label
                }
            };
            row.add(&mut program, label, k, op != 10)
        };
        let status = if mode == 0 {
            literal(&data, push)
        } else {
            weighted(&data, push)
        };
        let result = status
            .and_then(|_| row.finish(op, doc.day))
            .unwrap_or_else(|_| {
                if mode == 0 && str::from_utf8(&data).is_err() {
                    json!({"error":"not_utf8"})
                } else {
                    refusal.clone()
                }
            });
        serde_json::to_writer(&mut output, &result).map_err(|_| (11, index))?;
        output.write_all(b"\n").map_err(fail)?;
        output.flush().map_err(fail)?;
        index += 1;
    }
    if index == 0 {
        return Err((27, 0));
    }
    output.flush().map_err(fail)
}

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() != Some("0") {
        return ExitCode::from(12);
    }
    let input = io::BufReader::new(io::stdin().lock());
    match serve(input, io::BufWriter::new(io::stdout().lock())) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
