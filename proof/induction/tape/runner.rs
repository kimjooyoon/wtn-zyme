#[cfg(host)]
mod host;
#[cfg(kernel)]
mod live;

use serde_json::{Value, from_value, json};
use std::{
    env, fs,
    io::{self, Write},
};
use wtn_zyme::{
    Agent,
    book::{
        Book, Event, MAX_EVENTS, Receipt,
        tape::{ID, Tape},
    },
};

type Engine = Book<64, true>;
type Widths = [usize; 11];

fn word([op, actor, arg, n]: Event) -> Option<[u8; 9]> {
    let op = u8::try_from(op).ok()?;
    let [a, b] = u16::try_from(actor).ok()?.to_le_bytes();
    let [c, d] = u16::try_from(arg).ok()?.to_le_bytes();
    let [e, f, g, h] = u32::try_from(n).ok()?.to_le_bytes();
    Some([op, a, b, c, d, e, f, g, h])
}

fn request(mask: u16, events: &[Event]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(2 + 9 * events.len());
    raw.extend(mask.to_le_bytes());
    for &e in events {
        raw.extend(word(e).unwrap());
    }
    raw
}

fn columns(mask: u16) -> impl Iterator<Item = usize> {
    (0..11).filter(move |i| mask & (1 << i) != 0)
}

fn project(row: Receipt, mask: u16) -> Vec<u64> {
    columns(mask).map(|j| row[j]).collect()
}

fn width(mask: u16, sizes: &Widths) -> usize {
    columns(mask).map(|j| sizes[j]).sum()
}

fn expected(rows: &[Receipt], mask: u16, sizes: &Widths) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(rows.len() * width(mask, sizes));
    for row in rows {
        for j in columns(mask) {
            let mut rest = row[j];
            for _ in 0..sizes[j] {
                bytes.push((rest % 256) as u8);
                rest /= 256;
            }
            assert_eq!(rest, 0);
        }
    }
    bytes
}

fn schema(agent: &mut Agent) -> Widths {
    let descriptor = agent.request(&json!([51, ID])).unwrap();
    let registry: Value =
        serde_json::from_str(&fs::read_to_string("ecosystem/protocol.json").unwrap()).unwrap();
    assert!(
        registry["exchange"]
            .as_array()
            .unwrap()
            .contains(&json!([[51, ID], descriptor]))
    );
    let sizes: Widths = from_value(descriptor[5][0][2].clone()).unwrap();
    assert_eq!(descriptor[3], json!([0, MAX_EVENTS, 2047]));
    assert_eq!(descriptor[4], json!([[0, 2, 1], [1, 9, [1, 2, 2, 4]]]));
    assert_eq!(width(2047, &sizes), 52);
    sizes
}

fn ledger(agent: &mut Agent, es: &[Event]) -> Vec<Receipt> {
    let mut raw = agent.request(&json!([38, es])).unwrap();
    assert_eq!(raw[0], 38);
    assert_eq!(raw[1].as_array().unwrap().len(), es.len());
    from_value(raw[1].take()).unwrap()
}

fn pages(agent: &mut Agent, es: &[Event], mask: u16, rows: &[Receipt]) -> usize {
    let mut args = vec![json!(mask)];
    args.extend(es.iter().map(|e| json!(e)));
    let mut q = json!({"call":"ledger","args":args,"take":0});
    let mut offset = 0;
    let mut pages = 0;
    let mut retained = None;
    loop {
        q["remaining"] = json!(65536);
        q["tokens"] = json!(480);
        let answer = agent.request(&json!([52, q])).unwrap();
        assert_eq!(answer[0], 52);
        let page = &answer[1];
        let key = page["ref"].as_u64().unwrap();
        assert_eq!(page["n"], rows.len());
        if let Some(prior) = retained {
            assert_eq!(prior, key);
            let data = page["data"].as_array().unwrap();
            assert!((1..=3).contains(&data.len()));
            for values in data {
                assert_eq!(*values, json!(project(rows[offset], mask)));
                offset += 1;
            }
            pages += 1;
            if offset == rows.len() {
                assert!(page["next"].is_null());
                break;
            }
            assert_eq!(page["next"], json!({"get":key,"from":offset}));
        } else {
            assert!(page.get("data").is_none());
            retained = Some(key);
        }
        q = json!({"get":key,"from":offset,"take":3});
    }
    pages
}

struct Cutoff<'a> {
    left: usize,
    written: &'a mut Vec<u8>,
}

impl Write for Cutoff<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let n = self.left.min(bytes.len());
        self.written.extend_from_slice(&bytes[..n]);
        self.left -= n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Counts {
    pages: usize,
    masks: usize,
    partial: usize,
    malformed: usize,
    valid_prefixes: usize,
    rows: usize,
    failures: usize,
    writes: usize,
    input: usize,
    full: usize,
}

struct Sample {
    events: Vec<Event>,
    receipts: Vec<Receipt>,
    queried: Vec<Receipt>,
    writes: Vec<Event>,
    before: Vec<[u64; 8]>,
    after: Vec<[u64; 8]>,
}

impl Sample {
    fn from(agent: &mut Agent, spec: &Value, queries: &[Event]) -> Self {
        let events: Vec<Event> = from_value(spec["events"].clone()).unwrap();
        let mut oracle = ledger(agent, &[events.as_slice(), queries].concat());
        let queried = oracle.split_off(events.len());
        let mut model = Book::<64, false>::default();
        let mut compact = Engine::default();
        let mut projected = Engine::default();
        let mut writes = vec![];
        let mut before = vec![];
        let mut after = vec![];
        for (&event, &receipt) in events.iter().zip(&oracle) {
            let old = model.audit(1);
            before.push(old);
            assert_eq!(model.apply(event).unwrap(), receipt);
            assert_eq!(compact.apply(event).unwrap(), receipt);
            if event[0] > 1 && receipt[0] == 1 {
                assert_eq!(projected.apply(event).unwrap(), receipt);
                writes.push(event);
            } else {
                assert_eq!(model.audit(1), old);
                if receipt[0] == 0 {
                    assert_eq!(receipt, [0; 11]);
                }
            }
            assert_eq!(compact.audit(1), model.audit(1));
            assert_eq!(projected.audit(1), model.audit(1));
            after.push(model.audit(1));
        }
        assert_eq!(json!(model.audit(1)), spec["audit"]);
        for (&event, &receipt) in queries.iter().zip(&queried) {
            assert_eq!(model.observe(event), receipt);
            assert_eq!(compact.observe(event), receipt);
            assert_eq!(projected.observe(event), receipt);
        }
        Self {
            events,
            receipts: oracle,
            queried,
            writes,
            before,
            after,
        }
    }

    fn verify(
        &self,
        agent: &mut Agent,
        queries: &[Event],
        masks: &[u16],
        sizes: &Widths,
        counts: &mut Counts,
    ) {
        let mut seeded = Engine::default();
        for &e in &self.writes {
            assert_eq!(seeded.apply(e).unwrap()[0], 1)
        }
        for &mask in masks {
            let bytes = request(mask, &self.events);
            let tape = Tape::parse(&bytes).unwrap();
            assert_eq!(tape.events().len(), self.events.len());
            assert!(tape.events().eq(self.events.iter().copied()));
            let stride = width(mask, sizes);
            let output = expected(&self.receipts, mask, sizes);
            assert_eq!(tape.output_len(), self.events.len() * stride);
            assert_eq!(tape.output_len(), output.len());
            assert!(agent.packed(ID, &bytes).unwrap() == output);
            let reads = request(mask, queries);
            let mut view = vec![];
            Tape::parse(&reads)
                .unwrap()
                .write(seeded.clone(), true, &mut view)
                .unwrap();
            assert!(view == expected(&self.queried, mask, sizes));
            counts.pages += pages(agent, &self.events, mask, &self.receipts);
            counts.masks += 1;
            for cut in [0, stride - 1, stride, output.len() / 2, output.len() - 1] {
                let mut prefix = vec![];
                let result = tape.write(
                    Engine::default(),
                    false,
                    Cutoff {
                        left: cut,
                        written: &mut prefix,
                    },
                );
                assert_eq!(result, Err((11, cut / stride)));
                assert!(prefix == output[..cut]);
                counts.partial += 1;
            }
        }
        let bytes = request(2047, &self.events);
        for n in 0..bytes.len() {
            let cut = &bytes[..n];
            let expected = match n {
                0 | 1 => (9, 0),
                2 => (4, 0),
                _ if (n - 2) % 9 != 0 => (25, (n - 2) / 9),
                _ => {
                    let k = (n - 2) / 9;
                    let decoded = Tape::parse(cut).unwrap();
                    assert!(decoded.events().eq(self.events[..k].iter().copied()));
                    assert_eq!(
                        agent.packed(ID, cut).unwrap(),
                        expected(&self.receipts[..k], 2047, sizes)
                    );
                    counts.valid_prefixes += 1;
                    continue;
                }
            };
            assert_eq!(Tape::parse(cut).err(), Some(expected));
            assert_eq!(agent.packed(ID, cut), Err(expected));
            counts.malformed += 1;
        }
        counts.rows += self.events.len();
        counts.failures += self.receipts.iter().filter(|x| x[0] == 0).count();
        counts.writes += self.writes.len();
        counts.input += bytes.len();
        counts.full += self.events.len() * width(2047, sizes);
    }

    fn evidence(&self, i: usize, index: usize, mask: u16, sizes: &Widths) -> Value {
        let r = self.receipts[i];
        json!({"record":index,"mask":mask,"columns":columns(mask).collect::<Vec<_>>(),"input":self.events[i],"le":word(self.events[i]),"before":self.before[i],"after":self.after[i],"selected":project(r,mask),"bytes":expected(&[r],mask,sizes)})
    }
}

fn limits(agent: &mut Agent, cfg: &Value) -> usize {
    assert_eq!(Tape::MAX_BYTES, 2 + 9 * MAX_EVENTS);
    let mut denied = 0;
    for mask in [0u16, 2, 2046, 2048, 2049, 65535] {
        let mut raw = mask.to_le_bytes().to_vec();
        raw.push(0);
        assert_eq!(agent.packed(ID, &raw), Err((27, 0)));
        denied += 1;
    }
    let large: Vec<Event> = from_value(cfg["narrowing"].clone()).unwrap();
    for (&event, receipt) in large.iter().zip(ledger(agent, &large)) {
        assert!(word(event).is_none());
        assert_eq!(receipt, [0; 11]);
        let [op, a, b, n] = event;
        let lossy = [op & 255, a & 65535, b & 65535, n & u32::MAX as u64];
        assert_eq!(agent.packed(ID, &request(1, &[lossy])).unwrap(), [1]);
        denied += 1;
    }
    denied
}

fn optional(i: usize) -> Option<usize> {
    env::args()
        .nth(i)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or_else(|_| std::process::exit(2)))
}

fn main() {
    let cfg: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let mut agent = Agent::open(None).unwrap();
    assert_eq!(cfg["schema"]["descriptor"], json!([51, ID]));
    let sizes = schema(&mut agent);
    let queries: Vec<Event> = from_value(cfg["queries"].clone()).unwrap();
    let masks: Vec<u16> = from_value(cfg["masks"].clone()).unwrap();
    let cases = cfg["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| Sample::from(&mut agent, v, &queries))
        .collect::<Vec<_>>();
    let selected = optional(1);
    let mask = optional(2).unwrap_or(2047);
    if mask > 2047 || mask & 1 == 0 || (selected.is_none() && optional(2).is_some()) {
        std::process::exit(2);
    }
    let mut counts = Counts::default();
    let mut evidence = None;
    for sample in &cases {
        let offset = counts.rows;
        sample.verify(&mut agent, &queries, &masks, &sizes, &mut counts);
        if let Some(index) = selected
            && (offset..counts.rows).contains(&index)
        {
            let mask = mask as u16;
            let raw = agent.packed(ID, &request(mask, &sample.events)).unwrap();
            assert!(raw == expected(&sample.receipts, mask, &sizes));
            evidence = Some(sample.evidence(index - offset, index, mask, &sizes));
        }
    }
    if selected.is_some() && evidence.is_none() {
        std::process::exit(2);
    }
    counts.malformed += limits(&mut agent, &cfg);
    let mut report = json!({"v":1,"scope":"tape","rust":{
        "cases":cases.len(),"events":counts.rows,"failures":counts.failures,"writes":counts.writes,
        "input_bytes":counts.input,"full_bytes":counts.full,"status_bytes":counts.rows,
        "projections":counts.masks,"pages":counts.pages,"partial_io":counts.partial,
        "rejected":counts.malformed,"complete_prefixes":counts.valid_prefixes}});
    assert_eq!(report["rust"], cfg["rust"]);
    assert_eq!(cfg["schema"]["record"], json!([0, counts.rows - 1]));
    #[cfg(host)]
    {
        report["host"] = host::verify(&cfg, &cases, &queries, &sizes);
        assert_eq!(report["host"], cfg["host"]["expected"]);
    }
    #[cfg(kernel)]
    {
        report["kernel"] = live::verify(&agent, &cfg, &cases, &queries, &sizes);
        assert_eq!(report["kernel"], cfg["kernel"]["expected"]);
        report["capacity"] = live::capacity(&agent, &sizes);
        assert_eq!(report["capacity"], cfg["capacity"]["expected"]);
    }
    if let Some(value) = evidence {
        report["evidence"] = value;
    }
    println!("{report}");
}
