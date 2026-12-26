use super::super::{FRAME, bound::Stamp, envelope, json};
use super::{Policy, R, Request, Scope, Value, calls, policy, respond, span, take};
use std::io::{Read, Write};
use wtn_zyme::Plan;

#[path = "sequence.rs"]
pub(crate) mod sequence;

pub(in super::super) const SPEC: &[u8] = include_bytes!("../../../received.follow.json");
pub(in super::super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/24"));

fn packet(input: &mut impl Read, buf: &mut Vec<u8>) -> R<bool> {
    let mut len = [0; 4];
    match input.read_exact(&mut len[..1]) {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
        Err(_) => return Err((27, 0)),
        _ => (),
    }
    input.read_exact(&mut len[1..]).map_err(|_| (27, 0))?;
    let n = u32::from_le_bytes(len) as usize;
    if n > FRAME - 4 {
        return Err((4, 0));
    }
    if n < 8 {
        return Err((27, 0));
    }
    buf.clear();
    buf.extend(len);
    buf.resize(n + 4, 0);
    input.read_exact(&mut buf[4..]).map_err(|_| (27, 0))?;
    Ok(true)
}

fn publish(output: &mut impl Write, bytes: &[u8]) -> R<()> {
    if bytes.len() > 1 << 18 {
        return Err((4, 0));
    }
    output
        .write_all(bytes)
        .and_then(|_| output.flush())
        .map_err(|_| (21, 0))
}

fn stamps(scope: &Scope) -> R<[Stamp; 2]> {
    scope.bound.as_ref().ok_or((18, 0))?.stamps()
}

struct Session<'a> {
    scope: Scope,
    marks: [Stamp; 2],
    versions: [String; 2],
    status: u64,
    request: Request<'a>,
    actor: &'a str,
    purchases: Policy,
    follow: Plan,
}

impl Session<'_> {
    fn next(&mut self, bytes: &[u8]) -> R<Vec<u8>> {
        let frame = envelope(bytes)?;
        if frame.version != 24 || frame.n != self.request.names.len() {
            return Err((27, 0));
        }
        for (i, pin) in self.versions.iter().enumerate() {
            if frame.versions[i] != *pin {
                return Err((31, i));
            }
        }
        let mut data = frame.data;
        let action = take(&mut data, 1)?[0];
        let (first, mode) = calls(&mut data, frame.n)?;
        if action > 1 {
            return Err((26, 0));
        }
        if lines::to_hex(take(&mut data, 32)?) != self.request.quote {
            return Err((31, 5));
        }
        if !data.is_empty() {
            return Err((27, frame.n));
        }
        self.step(action, first, mode, None)
    }

    fn publish(&self, output: &mut impl Write, reply: &[u8]) -> R<()> {
        self.scope.bound.as_ref().ok_or((18, 0))?.release_reads()?;
        publish(output, reply)
    }

    fn step(
        &mut self,
        action: u8,
        first: u64,
        mode: u8,
        template: Option<&sequence::Replies<'_>>,
    ) -> R<Vec<u8>> {
        if self.status >= 2 {
            return Err((18, 0));
        }
        let now = stamps(&self.scope)?;
        if now[0] != self.marks[0] {
            return Err((31, 0));
        }
        let old = self.marks[1];
        let changed = now[1] != old;
        let preserved = if changed {
            if now[1].len < old.len || (now[1].len == old.len && now[1].modified == old.modified) {
                return Err((31, 1));
            }
            self.scope
                .deals
                .retained(&self.versions[1])
                .map_err(|_| (11, 1))?
                .is_some()
        } else {
            true
        };
        if !preserved {
            return Err((31, 1));
        }
        let (db, next) = self.scope.deals.read_versioned().map_err(|_| (11, 1))?;
        let same = next == self.versions[1];
        let stable = !changed || (now[1].len == old.len && preserved && same);
        let mut plan = self.follow.kernel()?;
        let &[head, read] = plan.apply(&[
            self.status,
            now[1].len,
            old.len,
            stable.into(),
            same.into(),
            preserved.into(),
            action.into(),
        ])?
        else {
            return Err((26, 0));
        };
        if head == 0 && read == 0 {
            return Err((31, 1));
        }
        let mut out = Vec::new();
        if head == 1 {
            let info = if same {
                json!({"unchanged":true})
            } else {
                json!({"day":db.day,"revision":next,"unchanged":false})
            };
            respond(
                &mut out,
                first,
                &json!({"content":[],"structuredContent":info}),
                0,
            )?;
        }
        if read == 1 {
            let at = first + head;
            let room = (1u64 << 53) - at;
            if room == 0 || (mode != 0 && self.request.names.len() as u64 + 2 > room) {
                return Err((26, room as usize));
            }
            if let Some(saved) = template {
                if !same || head != 0 || action != 1 || self.request.mode != mode {
                    return Err((31, 1));
                }
                saved.render(at, &mut out)?;
            } else {
                self.request.first = at;
                self.request.mode = mode;
                let (reply, status) =
                    self.request
                        .evaluate(db, &next, self.purchases.rules(self.actor, true)?)?;
                self.status = status;
                if out.is_empty() {
                    out = reply;
                } else {
                    out.extend(reply);
                }
            }
        }
        if stamps(&self.scope)? != now {
            return Err((31, 1));
        }
        self.versions[1] = next;
        self.marks = now;
        Ok(out)
    }
}

pub(in super::super) fn serve(
    actor: &str,
    mut input: impl Read,
    mut output: impl Write,
    planned: bool,
) -> R<()> {
    let mut open = Vec::new();
    if !packet(&mut input, &mut open)? {
        return Err((27, 0));
    }
    let mut frame = envelope(&open)?;
    let sequence = if planned {
        if frame.version != 25 || input.read(&mut [0u8]).map_err(|_| (27, 0))? != 0 {
            return Err((27, 0));
        }
        Some(sequence::Sequence::decode(&mut frame.data)?)
    } else if frame.version == 23 {
        None
    } else {
        return Err((27, 0));
    };
    let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(span::SPEC) {
        return Err((31, 2));
    }
    let follow = policy(&spec, CODE, 7, 2)?;
    let reference = span::Span::decode(&frame)?;
    let mut scope = Scope::open(true)?;
    let marks = stamps(&scope)?;
    let file = scope.bound.as_ref().ok_or((18, 0))?.records()?;
    let purchases = Policy::load()?;
    let (_, ledger) = scope.snapshot(&frame.versions)?;
    let rows = reference.load(&file, ledger)?;
    let request = reference.request(&rows)?;
    let (first, status) =
        request.evaluate(ledger, &frame.versions[1], purchases.rules(actor, true)?)?;
    scope.snapshot(&frame.versions)?;
    if stamps(&scope)? != marks {
        return Err((31, 1));
    }
    scope.bound.as_ref().ok_or((18, 0))?.release_reads()?;
    publish(&mut output, &first)?;
    let mut session = Session {
        scope,
        marks,
        versions: frame.versions,
        status,
        request,
        actor,
        purchases,
        follow,
    };
    if let Some(sequence) = sequence {
        return sequence.run(&mut session, &first, &mut output);
    }
    let mut buf = Vec::new();
    for i in 1.. {
        if !packet(&mut input, &mut buf)? {
            break;
        }
        if i >= 256 {
            return Err((4, i));
        }
        let reply = session.next(&buf)?;
        session.publish(&mut output, &reply)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transitions() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 7, 2).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for status in 0..13 {
            for prev in [1, 2, 1 << 23, 1 << 24] {
                for now in [prev - 1, prev, prev + 1] {
                    for flags in 0..8u64 {
                        let stable = flags & 1;
                        let same = (flags >> 1) & 1;
                        let prefix = (flags >> 2) & 1;
                        for action in 0..3 {
                            let unchanged = stable == 1 && same == 1 && now == prev;
                            let append = stable == 0 && same == 0 && now > prev && prefix == 1;
                            let head = status < 2 && action == 0 && (unchanged || append);
                            let read = status < 2
                                && ((action == 1 && unchanged) || (action == 0 && append));
                            assert_eq!(
                                kernel
                                    .apply(&[status, now, prev, stable, same, prefix, action])
                                    .unwrap(),
                                [u64::from(head), u64::from(read)]
                            );
                        }
                    }
                }
            }
        }
    }
}
