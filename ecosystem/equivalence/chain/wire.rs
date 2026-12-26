include!("../settlement/wire.rs");

use crate::CONTRACT;
use wtn_zyme::{Agent, Kernel, compile};

const SLOTS: usize = 4096;
type Template = (u8, u8, Vec<u8>, Value, [u8; 32]);

pub struct Permit {
    pub live: bool,
    actor: String,
    writes: u64,
    spend: u64,
    mask: u64,
}

impl Permit {
    pub fn parse(argv: &[String]) -> Option<Self> {
        let [op, mode, mask, writes, spend, who @ ..] = argv else {
            return None;
        };
        if op != "3" || !matches!(mode.as_str(), "0" | "52") || !(1..=100).contains(&who.len()) {
            return None;
        }
        let actor = String::from_utf8(
            who.iter()
                .map(|s| s.parse())
                .collect::<Result<_, _>>()
                .ok()?,
        )
        .ok()?;
        lines::events::name(&actor, 100).ok()?;
        let mask = mask.parse().ok()?;
        let writes = writes.parse().ok()?;
        if mask > 63 || writes > SLOTS as u64 {
            return None;
        }
        Some(Self {
            live: mode == "52",
            actor,
            mask,
            writes,
            spend: spend.parse().ok()?,
        })
    }

    fn debit(&mut self, gate: &mut Kernel<'_>, op: u8, cost: u64) -> R<()> {
        let args = [self.writes, self.spend, cost, (self.mask >> (op - 16)) & 1];
        let [1, n, left] = gate.apply(&args)? else {
            return Err((18, 0));
        };
        self.writes = *n;
        self.spend = *left;
        Ok(())
    }
}

pub enum Step<'a> {
    Receipt(usize),
    Write(String, Option<&'a str>),
    Read(&'static str, &'a str),
}

pub struct Plan<'a> {
    pub bank: Batch<'a>,
    pub steps: Vec<(u64, Step<'a>)>,
    pub growth: u64,
    pub writes: usize,
}

impl<'a> Data<'a> {
    fn name(&mut self, cap: usize) -> R<&'a str> {
        let n = u16::from_le_bytes(self.word()?) as usize;
        let s = self.text(n)?;
        if n == 0 || lines::events::name(s, cap).is_err() {
            return Err((27, 0));
        }
        Ok(s)
    }
}

struct Renderer<'a> {
    agent: Agent,
    templates: Vec<Template>,
    gate: Kernel<'a>,
    permit: Permit,
}

impl Renderer<'_> {
    fn action<'a>(&mut self, b: &mut Data<'a>, op: u8) -> R<Step<'a>> {
        let amount = if op < 20 {
            u64::from_le_bytes(b.word()?)
        } else {
            0
        };
        self.permit.debit(&mut self.gate, op, amount)?;
        let id = b.name(500)?.as_bytes();
        let by = self.permit.actor.as_bytes();
        let target = if matches!(op, 16 | 19) {
            Some(b.name(100)?)
        } else {
            None
        };
        if op == 19 && target.is_some_and(deals::is_proof) {
            return Err((26, 0));
        }
        let recipient = target.unwrap_or_default().as_bytes();
        let (event, variant, params) = match op {
            16 => (2, 1, json!([by, recipient, amount, id])),
            17 => (3, 1, json!([by, amount, id])),
            18 => (4, 0, json!([id, by, amount])),
            19 => (4, 1, json!([id, by, amount, recipient])),
            20 => (5, 0, json!([id, by])),
            21 => (14, 0, json!([id, by])),
            _ => return Err((26, 0)),
        };
        let (_, _, _, program, pin) = self
            .templates
            .iter()
            .find(|row| row.0 == event && row.1 == variant)
            .ok_or((26, 0))?;
        let mut response = self
            .agent
            .request(&json!([46, lines::to_hex(pin), program, params]))?;
        let bytes: Vec<u8> = serde_json::from_value(response[1].take()).map_err(|_| (27, 0))?;
        let mut line = String::from_utf8(bytes).map_err(|_| (27, 0))?;
        if line.pop() != Some('\n')
            || line.contains(['\n', '\r', '#'])
            || line.split(' ').nth(if op <= 17 { 1 } else { 2 }) != Some(self.permit.actor.as_str())
        {
            return Err((18, 0));
        }
        Ok(Step::Write(line, target))
    }
}

pub fn program(body: &[u8], permit: Permit) -> R<Plan<'_>> {
    let mut b = Data(body);
    if b.take(4)? != [147, 3, 7, 198] || u32::from_be_bytes(b.word()?) as usize != b.0.len() {
        return Err((27, 0));
    }
    if lines::to_hex(b.take(32)?) != deals::hash(CONTRACT) {
        return Err((31, 0));
    }
    if b.name(100)? != permit.actor {
        return Err((18, 0));
    }
    let width = b.size()?;
    let bank = decode(b.take(width)?)?;
    let n = b.size()?;
    if !(1..=SLOTS).contains(&n) || bank.ops.len() > n {
        return Err((4, 0));
    }
    let mut rules: Value = serde_json::from_slice(CONTRACT).map_err(|_| (27, 0))?;
    let code: Vec<u8> = serde_json::from_value(rules["code"].take()).map_err(|_| (27, 0))?;
    let plan = compile(&code)?;
    let mut library: Value =
        serde_json::from_str(include_str!("../delivery.json")).map_err(|_| (27, 0))?;
    let mut render = Renderer {
        agent: Agent::certified()?,
        templates: serde_json::from_value(library["templates"].take()).map_err(|_| (27, 0))?,
        gate: plan.kernel()?,
        permit,
    };
    let mut steps = Vec::with_capacity(n);
    let (mut growth, mut writes, mut next) = (0, 0, 0);
    for i in 0..n {
        let mut parse = || -> R<_> {
            let [tag] = b.word()?;
            let flag = u64::from(tag >> 7);
            let op = tag & 127;
            let step = match op {
                0 if flag == 0 => {
                    let cond = bank.ops.get(next).ok_or((23, i))?.0;
                    next += 1;
                    return Ok((cond, Step::Receipt(next - 1)));
                }
                16..=21 => {
                    let step = render.action(&mut b, op)?;
                    if let Step::Write(s, _) = &step {
                        growth += s.len() as u64 + 1;
                        writes += 1;
                    }
                    step
                }
                32 => Step::Read("balance", b.name(100)?),
                33 => Step::Read("claim", b.name(500)?),
                34 => Step::Read("usage", b.name(100)?),
                35 => Step::Read("audit", ""),
                _ => return Err((26, i)),
            };
            Ok((flag, step))
        };
        steps.push(parse().map_err(|(e, _)| (e, i))?)
    }
    if next != bank.ops.len() || !b.0.is_empty() {
        return Err((27, n));
    }
    Ok(Plan {
        bank,
        steps,
        growth,
        writes,
    })
}
