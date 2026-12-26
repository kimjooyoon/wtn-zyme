use crate::{Host, pin};
use serde_json::{Value, json, to_vec};
use std::fmt::Write;

pub const CAP: usize = 1 << 20;

fn source(n: usize) -> Value {
    let mut nodes = vec![json!([1, 3]); 4];
    nodes.extend((0..4).map(|i| json!([5, 7, [i]])));
    nodes.extend(std::iter::repeat_n(json!([5, 17, []]), n));
    json!([2, nodes])
}

fn graph(n: usize, args: &Value) -> Value {
    json!([[0, source(1), args], [3, 0, 4, 1], [2, 1, n - 1], [1, 0, 2]])
}

fn prepare(n: usize, size: usize) -> (Vec<Vec<u8>>, usize) {
    let empty = vec![Vec::<u8>::new(); 4];
    let fixed = to_vec(&graph(n, &json!(empty))).unwrap().len();
    let skip = fixed - 4 + 4 * 65535 * 4 - size;
    let mut args = vec![vec![255u8; 65535]; 4];
    args[3].truncate(65535 - skip / 4);
    args[3][..skip % 4].fill(99);
    (args, skip % 4)
}

fn verify_bytes(out: &Value, args: &[Vec<u8>], n: usize) -> usize {
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for (i, raw) in args.iter().enumerate() {
        let start = data.len();
        data.extend_from_slice(b"check ");
        data.extend(hex::encode(raw).bytes());
        data.push(10);
        offsets.push([i + 4, start, data.len() - start]);
    }
    for i in 0..n {
        offsets.push([i + 8, data.len(), 4]);
        data.extend_from_slice(b"day\n");
    }
    assert_eq!(out[0], 46);
    assert!(
        out[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap())
            .eq(data.iter().copied().map(u64::from))
    );
    assert!(out[2] == json!(offsets));
    data.len()
}

pub struct Sample {
    pub graph: usize,
    pub days: usize,
    pub op: u64,
    pub base: usize,
    pub compact: usize,
    pub trace: String,
    pub summary: Value,
}

impl Sample {
    fn expected(&self, overhead: usize) -> u64 {
        if self.graph + overhead <= CAP && self.graph + 5 > CAP {
            0
        } else if self.graph + 5 <= CAP && self.compact < self.base {
            58
        } else {
            46
        }
    }

    pub fn matches(&self, overhead: usize) -> bool {
        self.op == self.expected(overhead)
    }

    pub fn statement(&self, id: usize, overhead: usize, code: &mut String) {
        writeln!(
            code,
            "theorem sample{id} : measure {overhead} {} {} = {} := by decide +kernel",
            self.days, self.graph, self.trace
        )
        .unwrap();
    }
}

pub fn run(host: &mut Host, n: usize, size: usize) -> Sample {
    let (raw, narrow) = prepare(n, size);
    let args = json!(raw);
    let src = source(n);
    let g = graph(n, &args);
    let frame = json!([58, g]);
    let k = pin(&src);
    let p = pin(&frame);
    let original = json!([46, k, src, args]);
    let candidate = json!([58, p, g, [3, k]]);
    let base = to_vec(&original).unwrap().len();
    let compact = to_vec(&candidate).unwrap().len();
    let header = to_vec(&frame).unwrap().len();
    assert_eq!(to_vec(&g).unwrap().len(), size);
    assert_eq!(header, size + 5);
    assert_eq!(compact, size + 143);
    let ticket = host.ask(json!([45, src]));
    assert_eq!(ticket[0], 45);
    assert_eq!(ticket[1], k);
    assert_eq!(ticket[2][0], json!([3, 3, 3, 3]));
    assert_eq!(ticket[2][2], json!((4..8 + n).collect::<Vec<_>>()));
    let direct = host.ask(original.clone());
    let width = verify_bytes(&direct, &raw, n);
    let digest = crate::wire::sha(&to_vec(&direct).unwrap());
    let explicit = host.ask(frame);
    if header <= CAP {
        assert_eq!(explicit, json!([58, n + 4, width, p]));
    } else {
        assert_eq!(explicit, json!([-1, 4, 0]));
        assert_eq!(host.ask(candidate.clone()), json!([-1, 4, 0]));
    }
    let chosen = host.ask(json!([61, src, args]));
    let (op, choice, length) = if chosen[0] == 61 {
        let packet = &chosen[1];
        let op = packet[0].as_u64().unwrap();
        assert!(matches!(op, 46 | 58));
        assert!(packet == if op == 46 { &original } else { &candidate });
        let len = to_vec(packet).unwrap().len();
        assert_eq!(chosen[2], json!([base, len]));
        assert_eq!(chosen[3], k);
        assert_eq!(chosen[4], digest);
        assert_eq!(chosen.as_array().unwrap().len(), 5);
        assert!(host.ask(packet.clone()) == direct);
        (op, if op == 58 { "some true" } else { "some false" }, len)
    } else {
        assert_eq!(chosen, json!([-1, 4, 0]));
        (0, "none", 0)
    };
    let trace = format!(
        "⟨{header},{},{},{narrow},{},{width},{},{base},{compact},{},{choice},{length}⟩",
        to_vec(&args).unwrap().len(),
        raw[3].len(),
        to_vec(&src).unwrap().len(),
        direct[2].as_array().unwrap().len(),
        explicit[0] == 58
    );
    Sample {
        graph: size,
        days: n,
        op,
        base,
        compact,
        trace,
        summary: json!([
            n,
            size,
            header,
            raw[3].len(),
            narrow,
            width,
            base,
            compact,
            op,
            length,
            k,
            digest
        ]),
    }
}
