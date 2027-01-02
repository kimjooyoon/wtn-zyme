use crate::{R, Value, json, tranche::Step};

mod generated;
mod program;
pub use program::Program;
pub(crate) use program::{LOST, NEVER, READ};

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2270,
        key: "checkpoint.floor_program",
        name: "pq_floor_ir",
        fields: &["1 compare 2 trace 3 replay 4 pair 5 match"],
        tags: "pq_floor_ir wtn pq-floor compare predecessor compare-and-swap source proof",
        out: "program, pinned original, status map, no verification or dispatch",
        after: None,
    },
    Step {
        id: 2271,
        key: "checkpoint.floor",
        name: "pq_floor",
        fields: &[
            "1..64 [op:0 init|1 read|2 advance,exists,exact,prev_checkpoint,prev_state,parent,h,r,next_h,next_r]",
        ],
        tags: "pq_floor wtn pq-floor read write init advance checkpoint restore conflict stale",
        out: "digit per row 0 invalid 1 missing 2 exists 3 mismatch 4 conflict 5 init 6 match 7 advance, simulation only",
        after: Some(2270),
    },
    Step {
        id: 2272,
        key: "checkpoint.floor_trace",
        name: "pq_floor_trace",
        fields: &[
            "id|[left,right] 0 absent",
            "1..64 [height,release,state,head,prev,prior,parent] id=index+1 prev 0 external",
            "1..64 [0 init|1 read|2 advance,id,0 ack|1 lost write]",
        ],
        tags: "pq_floor_trace wtn pq-floor serial checkpoint replay competing writes rollback stale lost ack paired starts",
        out: "synthetic pq_floor codes, ? stops at [offset,old,target], no retry",
        after: Some(2271),
    },
];

#[rustfmt::skip]
pub(crate) const COMPARE:&[u8]=&[
    130,10,0,35,129,10,1,10,2,37,10,3,37,10,4,37,10,5,37,35,41,
    10,0,128,40,133,10,1,129,40,131,45,43,45,
    10,0,129,40,129,10,1,129,40,130,10,2,129,40,131,45,32,45,32,45,32,
    10,0,130,40,129,10,1,129,40,131,
    10,3,129,40,10,4,129,40,41,10,5,129,40,41,
    10,6,129,35,41,10,8,10,6,43,129,40,41,10,9,10,7,43,129,40,41,
    131,45,32,45,32,45,32,45,48,
];

pub fn ir() -> Value {
    json!({
        "wtn":["84030c55c7ec21dc802ffe758501bb6474ecb345","src/bin/wtn-asset/pq/floor_rule.rs",
         "6e5145f55f89605eae0d6f94b443822283b7aabf26caabfbe040e7cc13654f38"],
        "successor":crate::checkpoint::ir()["wtn"],
        "pq_floor":[COMPARE,STEPS[1].fields,["invalid","pq_floor_missing","pq_floor_exists",
            "pq_floor_mismatch","pq_floor_conflict","init","read","advance"]],
        "proof":"proof/ledger/floor.smt2","scope":"locked_comparison_only","effects":[],"validates":[],
        "requires":["wtn-asset pq-floor","independent_latest","certificate","verified_release_for_write","locked_local_record"],
        "sign":false,"current":null,"authority":[],"retry":false
    })
}

#[inline]
pub fn compare(row: &[u64; 10]) -> R<u64> {
    generated::compare(row).map(|[x]| x).ok_or((7, 0))
}

pub(crate) const LIMIT: usize = 64;
const UNKNOWN: u64 = LIMIT as u64 + 1;

#[rustfmt::skip]
pub(crate) const NEXT: &[u8] = &[
    10,0,133,40,10,0,135,40,42,4,128,128,40,46,10,1,45,5,10,2,45,37,
    10,1,193,40,10,3,129,40,42,193,45,37,48,
];

fn trace_ir() -> Value {
    json!({
        "compose":[["pq_floor_ir",1],["next",NEXT,["code","stored","target","lost"],UNKNOWN]],
        "task":[STEPS[2].name,STEPS[2].fields,STEPS[2].out],
        "aliases":"synthetic u64 nonzero state and head, same id means exact checkpoint",
        "assumes":["serialized_after_validation","no_unobserved_writer","persistence_on_ack"],
        "excludes":["certificates","storage","runtime","current","authority"],
        "proof":"proof/ledger/floor.smt2","effects":[],"retry":false
    })
}

fn bounded(v: &Value) -> R<&[Value]> {
    let rows = v.as_array().ok_or((27, 0))?;
    if !(1..=LIMIT).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    Ok(rows)
}

fn words<const N: usize>(row: &Value, i: usize) -> R<[u64; N]> {
    let fields = row.as_array().filter(|v| v.len() == N).ok_or((27, i))?;
    let mut out = [0; N];
    for (slot, v) in out.iter_mut().zip(fields) {
        *slot = v.as_u64().ok_or((27, i))?;
    }
    Ok(out)
}

pub struct Trace {
    start: u64,
    max: u64,
    points: [[u64; 7]; LIMIT + 1],
    events: [[u64; 3]; LIMIT],
    len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Lowered,
    Folded,
    Consecutive,
}

pub type Transcript = ([u8; LIMIT], Option<u64>, Option<[u64; 3]>);

impl Trace {
    pub fn parse(initial: &Value, table: &Value, steps: &Value) -> R<Self> {
        let rows = bounded(table)?;
        let events = bounded(steps)?;
        let n = rows.len() as u64;
        let start = initial.as_u64().filter(|&v| v <= n).ok_or((27, 0))?;
        let mut points = [[0u64; 7]; LIMIT + 1];
        for (i, row) in rows.iter().enumerate() {
            let data @ [height, _, state, head, prev, prior, parent] = words(row, i)?;
            if height < 2
                || [state, head, prior, parent].contains(&0)
                || head == parent
                || prev > n
                || prev == i as u64 + 1
                || points[1..=i]
                    .iter()
                    .any(|p| p[2] == state && p[..4] != data[..4])
            {
                return Err((27, i));
            }
            points[i + 1] = data;
        }
        let mut trace = Self {
            start,
            max: n,
            points,
            events: [[0; 3]; LIMIT],
            len: 0,
        };
        for (i, row) in events.iter().enumerate() {
            match words(row, i) {
                Ok(data @ [op, target, lost])
                    if op <= 2
                        && (1..=n).contains(&target)
                        && lost <= 1
                        && (op != 1 || lost == 0) =>
                {
                    trace.events[i] = data;
                    trace.len += 1;
                }
                _ => {
                    trace.replay(Engine::Lowered)?;
                    return Err((27, i));
                }
            }
        }
        Ok(trace)
    }

    pub fn initial(&self) -> u64 {
        self.start
    }
    pub fn events(&self) -> &[[u64; 3]] {
        &self.events[..self.len]
    }
    pub fn points(&self) -> &[[u64; 7]] {
        &self.points[..=self.max as usize]
    }

    pub fn replay(&self, engine: Engine) -> R<Transcript> {
        match engine {
            Engine::Lowered => self.execute::<false, false>(),
            Engine::Folded => self.execute::<true, false>(),
            Engine::Consecutive => self.execute::<true, true>(),
        }
    }

    fn execute<const FOLDED: bool, const CACHE: bool>(&self) -> R<Transcript> {
        let points = &self.points;
        let mut stored = self.start;
        let mut previous = None;
        let mut codes = [0; LIMIT];
        for (i, &[op, target, lost]) in self.events().iter().enumerate() {
            if CACHE
                && op == 1
                && let Some((id, code)) = previous
                && target == id
            {
                codes[i] = code;
                continue;
            }
            let [h, r, state, head, ..] = points[stored as usize];
            let [nh, nr, _, _, prev, prior, parent] = points[target as usize];
            let linked = stored != 0 && prev == stored;
            let input = [
                op,
                u64::from(stored != 0),
                u64::from(target == stored),
                u64::from(linked),
                u64::from(linked && prior == state),
                u64::from(head == parent),
                h,
                r,
                nh,
                nr,
            ];
            let code = if FOLDED {
                crate::checkpoint::folded::compare(&input)
            } else {
                compare(&input)?
            };
            let [next] = generated::next(&[code, stored, target, lost]).ok_or((7, i))?;
            if next == UNKNOWN {
                if !matches!(code, 5 | 7) {
                    return Err((27, i));
                }
                codes[i] = b'?';
                return Ok((codes, None, Some([i as u64, stored, target])));
            } else {
                if next > self.max || !(1..=7).contains(&code) {
                    return Err((31, i));
                }
                codes[i] = b'0' + code as u8;
            }
            previous = (CACHE && op == 1).then_some((target, codes[i]));
            stored = next;
        }
        Ok((codes, Some(stored), None))
    }

    fn codes<'a>(&self, t: &'a Transcript) -> R<&'a str> {
        let end = match t.2 {
            Some([i, ..]) if i < self.len as u64 => i as usize + 1,
            Some(_) => return Err((31, 0)),
            None => self.len,
        };
        std::str::from_utf8(&t.0[..end]).map_err(|_| (31, 0))
    }

    pub fn view(&self, engine: Engine) -> R<Value> {
        self.preview(self.replay(engine)?)
    }

    pub fn preview(&self, t: Transcript) -> R<Value> {
        let (_, stored, unknown) = t;
        let codes = self.codes(&t)?;
        Ok(json!({"codes":codes,"stored":stored,"unknown":unknown,
        "scope":"synthetic","current":null,"verified":false,"retry":false}))
    }
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    match (op, args) {
        ("pq_floor_ir", [n]) if n.as_u64() == Some(1) => Ok(ir()),
        ("pq_floor_ir", [n]) if n.as_u64() == Some(2) => Ok(trace_ir()),
        ("pq_floor_ir", [n]) if n.as_u64() == Some(3) => Ok(json!({
            "argv":["sh","ci/blood/check.sh","ordered"],"scope":"synthetic_locked_trace",
            "proof":"proof/floortrace/Serial.lean","requires":["blood_lean",6],
            "stdin":"[initial,table,steps]","offline":["replay","GROUP_DIR"],"ci":["suite"],
            "authority":[],"retry":false,"current":null
        })),
        ("pq_floor_ir", [n]) if n.as_u64() == Some(4) => Ok(json!({
            "task":"pq_floor_trace","args":[["left","right"],"table","steps"],
            "first_code":"zero-based or null, compare end states separately",
            "word":["guard 0 init 1..64 prev 65 never 66 read","target + 128 lost","span"],
            "proof":"proof/floortrace/Program.lean","authority":[],"retry":false,"current":null
        })),
        ("pq_floor_ir", [n]) if n.as_u64() == Some(5) => Ok(json!({
            "task":"pq_floor_match","args":["table","steps","observed"],
            "pattern":"1..7 exact . omitted ? lost write then stop",
            "hex":"bit id, bit 0 absent","first_empty":"zero-based",
            "proof":"proof/floortrace/Origins.lean","argv":["sh","ci/blood/check.sh","ordered"],
            "stdin":["pq_floor_match","table","steps","pattern|pattern[2..128]"],"retry":false
        })),
        ("pq_floor", [rows]) => crate::checkpoint::batch(rows, compare, b"01234567"),
        ("pq_floor_trace", [initial, table, steps]) => {
            if let Some([left, right]) = initial.as_array().map(Vec::as_slice) {
                return Trace::parse(left, table, steps)?.pair(right);
            }
            Trace::parse(initial, table, steps)?.view(Engine::Lowered)
        }
        _ => Err((27, 0)),
    }
}
