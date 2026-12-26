use super::*;
use std::fmt::Write;

fn events(xs: &[Event]) -> String {
    let rows = xs
        .iter()
        .map(|[op, who, arg, n]| format!("⟨{op},{who},{arg},{n}⟩"))
        .collect::<Vec<_>>();
    format!("[{}]", rows.join(","))
}

fn bytes(xs: &[u8]) -> String {
    let chunks = xs
        .chunks(24)
        .map(|chunk| format!("{chunk:?}"))
        .collect::<Vec<_>>();
    format!("(List.flatten [{}] : Octets.Bytes)", chunks.join(","))
}

struct Comparison {
    source: String,
    names: Vec<String>,
}

impl Comparison {
    fn check(&mut self, claim: String) {
        let name = format!("live{}", self.names.len());
        writeln!(self.source, "theorem {name} : {claim} := by decide +kernel").unwrap();
        self.names.push(format!("\x60\x60{name}"));
    }

    fn data(&mut self, name: &str, kind: &str, value: String) {
        writeln!(self.source, "def {name} : {kind} := {value}").unwrap();
    }

    fn exchange(&mut self, mask: u16, events: &str, rows: &str, request: &[u8], response: &[u8]) {
        self.check(format!("parse {} = .inr ({mask},{events})", bytes(request)));
        self.check(format!("emit {mask} {rows} = {}", bytes(response)));
    }
}

pub fn verify(
    agent: &Agent,
    cfg: &Value,
    samples: &[Sample],
    queries: &[Event],
    sizes: &Widths,
) -> Value {
    let masks: Vec<u16> = from_value(cfg["kernel"]["mask"].clone()).unwrap();
    assert_eq!(masks.len(), samples.len());
    let mut proof = Comparison {
        source: "import TapeAudit\nnamespace TapeProof\n".into(),
        names: vec![],
    };
    proof.check(format!("widths = {sizes:?} ∧ Book.limit = {MAX_EVENTS}"));
    proof.data("queries", "List Book.Event", events(queries));
    let mut counts = [0; 2];
    for (i, (case, mask)) in samples.iter().zip(masks).enumerate() {
        let es = format!("input{i}");
        let rs = format!("receipts{i}");
        let ws = format!("writes{i}");
        let qs = format!("observed{i}");
        proof.data(&es, "List Book.Event", events(&case.events));
        proof.data(&rs, "List Book.Row", format!("{:?}", case.receipts));
        proof.data(&ws, "List Book.Event", events(&case.writes));
        proof.data(&qs, "List Book.Row", format!("{:?}", case.queried));
        proof.check(format!("(Book.run {{}} {es}).2 = {rs}"));
        proof.check(format!("Book.Streaming.entries {{}} {es} = {ws}"));
        proof.check(format!(
            "queries.map (Book.Streaming.inspect (Book.run {{}} {ws}).1) = {qs}"
        ));
        let input = request(mask, &case.events);
        let raw = agent.packed(ID, &input).unwrap();
        proof.exchange(mask, &es, &rs, &input, &raw);
        let mut seeded = Engine::default();
        for &event in &case.writes {
            assert_eq!(seeded.apply(event).unwrap()[0], 1);
        }
        let lookup = request(mask, queries);
        let mut view = vec![];
        Tape::parse(&lookup)
            .unwrap()
            .write(seeded, true, &mut view)
            .unwrap();
        proof.exchange(mask, "queries", &qs, &lookup, &view);
        counts[0] += input.len() + lookup.len();
        counts[1] += raw.len() + view.len();
    }
    let faults = [
        vec![],
        vec![1],
        vec![2, 0, 0],
        vec![1, 0],
        vec![1, 0, 0],
        vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ];
    for xs in &faults {
        let (code, index) = agent.packed(ID, xs).unwrap_err();
        proof.check(format!("parse {} = .inl ({code},{index})", bytes(xs)));
    }
    writeln!(
        proof.source,
        "run_cmd audit [{}]\nend TapeProof",
        proof.names.join(",")
    )
    .unwrap();
    fs::write(env::var_os("TAPE_CASES").unwrap(), proof.source).unwrap();
    let [input_bytes, output_bytes] = counts;
    json!({"comparisons":proof.names.len(),"faults":faults.len(),"input_bytes":input_bytes,"output_bytes":output_bytes,
           "events":samples.iter().map(|s|s.events.len()).sum::<usize>(),"reads":samples.len()*queries.len()})
}

pub fn capacity(agent: &Agent, sizes: &Widths) -> Value {
    let deposit = [2, 65535, 0, 1_000_000_000];
    let pay = [7, 65535, 0, 999_999_981];
    let fee = 50_000_000;
    let net = pay[3] - fee;
    let issued = deposit[3] * (MAX_EVENTS as u64 - 1);
    let balance = issued - pay[3];
    let mask = 1 | 1 << 2 | 1 << 7 | 1 << 9;
    let mut events = vec![deposit; MAX_EVENTS];
    events[MAX_EVENTS - 1] = pay;
    let mut input = request(mask, &events);
    assert_eq!(input.len(), Tape::MAX_BYTES);
    let output = agent.packed(ID, &input).unwrap();
    assert_eq!(width(mask, sizes), 19);
    let (chunks, extra) = output.as_chunks::<19>();
    assert!(extra.is_empty());
    assert_eq!(chunks.len(), MAX_EVENTS);
    let mut model = Engine::default();
    let last = MAX_EVENTS - 1;
    for (i, bytes) in chunks[..last].iter().enumerate() {
        let value = (i as u64 + 1) * deposit[3];
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes[1..7], value.to_le_bytes()[..6]);
        assert_eq!(bytes[7..], [0; 12]);
        assert_eq!(
            model.apply(deposit).unwrap(),
            [1, 0, value, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }
    let mut spare = vec![];
    let batch = request(mask, &[pay, deposit]);
    assert_eq!(
        Tape::parse(&batch)
            .unwrap()
            .write(model.clone(), false, &mut spare),
        Err((4, 2))
    );
    assert!(spare.is_empty());
    let receipt = [1, 0, balance, 0, 0, 0, 0, net, 0, fee, 0];
    let final_word = request(mask, &[pay]);
    let last_tape = Tape::parse(&final_word).unwrap();
    last_tape.write(model.clone(), false, &mut spare).unwrap();
    assert_eq!(spare, chunks[last]);
    assert_eq!(spare, expected(&[receipt], mask, sizes));
    assert_eq!(model.apply(pay).unwrap(), receipt);
    assert_eq!(model.len(), MAX_EVENTS);
    assert_eq!(model.audit(1), [1, issued, issued - fee, 0, fee, 0, 0, 1]);
    let mut denied = vec![];
    assert_eq!(
        last_tape.write(model.clone(), false, &mut denied),
        Err((4, 1))
    );
    assert!(denied.is_empty());
    let lookups = [[0, 65535, 0, 0], [0, 0, 0, 0], deposit];
    let rows = [
        [1, 0, balance, 0, 0, 0, 0, 0, 0, fee, 0],
        [1, 0, net, 0, 0, 0, 0, 0, 0, fee, 0],
        [0; 11],
    ];
    for read_mask in [1, 2047] {
        let mut view = vec![];
        let query = request(read_mask, &lookups);
        Tape::parse(&query)
            .unwrap()
            .write(model.clone(), true, &mut view)
            .unwrap();
        assert_eq!(view, expected(&rows, read_mask, sizes));
    }
    input.extend(word(deposit).unwrap());
    assert_eq!(agent.packed(ID, &input), Err((4, MAX_EVENTS + 1)));
    input.push(0);
    assert_eq!(agent.packed(ID, &input), Err((25, MAX_EVENTS + 1)));
    json!({"rows":MAX_EVENTS,"stride":19,"balance":balance,"net":net,"fee":fee,"read_at_limit":6,
          "rejected":[[4,2],[4,1],[4,MAX_EVENTS+1],[25,MAX_EVENTS+1]]})
}
