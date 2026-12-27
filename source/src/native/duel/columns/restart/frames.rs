use super::{Reopened, Result, Value, check, digest, hash, json, push, reject};
use hex::encode;

struct Boundaries {
    frames: Vec<Value>,
    ends: Vec<usize>,
    offsets: Vec<(usize, usize)>,
    checkpoints: Vec<Value>,
    lineage: String,
}

impl Boundaries {
    fn from(data: &Reopened) -> Result<Self> {
        let rows: Vec<_> = data.image.split_inclusive(|c| *c == 10).collect();
        check(
            rows.len() == 4 && rows[0].len() == data.prefix,
            "restart_members",
        )?;
        let lineage = digest(&json!([
            "zyme.restart",
            data.source["receipt_query"],
            data.source["revision"][0]
        ]))?;
        let mut root = digest(&json!(["zyme.crash.root", 1, lineage]))?;
        let mut checkpoints = vec![json!([lineage, 0, root])];
        let mut end = 0;
        let mut bytes = 0;
        let mut frames = vec![];
        let mut offsets = vec![];
        let mut ends = vec![0];
        for (group, range) in [(1, 0..1), (2, 1..4)] {
            let mut members = vec![];
            for k in range {
                let body = rows[k];
                end += 6 + body.len();
                ends.push(end);
                frames.push(json!([group, k + 1, body.len(), encode(body)]));
                bytes += body.len();
                offsets.push((k + 1, bytes));
                members.push((k + 1, body));
            }
            frames.push(json!([
                group,
                0,
                2,
                encode((members.len() as u16).to_be_bytes())
            ]));
            end += 8;
            ends.push(end);
            root = digest(&json!([root, group, end, members]))?;
            checkpoints.push(json!([lineage, end, root]));
        }
        Ok(Self {
            frames,
            ends,
            offsets,
            checkpoints,
            lineage,
        })
    }

    fn stream(&self, upto: usize) -> Value {
        json!([self.ends[6], upto, self.frames])
    }

    fn cuts(&self, jobs: &mut Vec<Value>, data: &Reopened) {
        let full = self.ends[6];
        let head = &data.image[..data.prefix];
        for k in 0..=full {
            let safe = self
                .ends
                .iter()
                .copied()
                .rev()
                .find(|&n| n <= k)
                .unwrap_or_default();
            for seen in [k, full].into_iter().take(1 + usize::from(k != full)) {
                push(
                    jobs,
                    "crash_prefix",
                    json!([[seen, k, self.frames]]),
                    json!(["prefix", safe, seen - safe]),
                );
            }
            let log = self.stream(k);
            let n = usize::from(k >= self.ends[2]) + usize::from(k == full);
            let count = [0, 1, 4][n];
            let visible = match n {
                0 => &[][..],
                1 => head,
                _ => &data.image,
            };
            let pending: Vec<_> = [1, 3, 4, 5]
                .iter()
                .enumerate()
                .filter_map(|(i, &p)| (i >= count && self.ends[p] <= k).then_some(i + 1))
                .collect();
            push(
                jobs,
                "crash_group",
                json!([log, self.lineage]),
                json!([
                    encode(visible),
                    &self.offsets[..count],
                    pending,
                    self.checkpoints[n]
                ]),
            );
            for (i, &(id, end)) in self.offsets.iter().enumerate() {
                let start = if i == 0 { 0 } else { self.offsets[i - 1].1 };
                let group = 1 + usize::from(id > 1);
                let answer = if id <= count {
                    json!(["recorded", encode(&data.image[start..end]), false])
                } else {
                    json!(["hold", null, false])
                };
                push(jobs, "crash_reply", json!([log, [group, id]]), answer);
            }
        }
        let log = self.stream(full);
        for (k, frame) in self.frames.iter().enumerate() {
            let mut damage = log.clone();
            damage[2][k][2] = json!(frame[2].as_u64().unwrap() + 1);
            let refused = json!(["quarantine", self.ends[k], "length"]);
            push(jobs, "crash_gap", json!([damage]), refused.clone());
            push(jobs, "crash_reply", json!([damage, [2, 4]]), refused);
        }
        let graph = json!([
            [1, "effect", []],
            [2, "effect", [1]],
            [3, "effect", [1]],
            [4, "effect", [1]],
            [5, "read", [2, 3, 4]],
            [6, "effect", [1]]
        ]);
        for ack in [json!([1, 4]), json!([4, 1]), json!([3, 2])] {
            push(
                jobs,
                "crash_frontier",
                json!([log, ack, graph]),
                json!(["frontier", [1, 2, 3, 4], [5], [], [6]]),
            );
            let lost = ack
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_u64)
                .filter(|x| *x > 1)
                .min()
                .unwrap();
            push(
                jobs,
                "crash_frontier",
                json!([self.stream(full - 1), ack, graph]),
                json!(["hold", "missing_commit", lost]),
            );
        }
        push(
            jobs,
            "crash_frontier",
            json!([self.stream(full - 1), [1], graph]),
            json!(["frontier", [1], [], [[5, [2, 3, 4]]], [2, 3, 4, 6]]),
        );
        for (i, row) in self.frames.iter().enumerate().filter(|(_, r)| r[1] != 0) {
            let group = if i == 0 { 2 } else { 1 };
            push(
                jobs,
                "crash_reply",
                json!([log, [group, row[1]]]),
                json!(["hold", null, false]),
            );
        }
    }

    fn rebuild(&self, jobs: &mut Vec<Value>, data: &Reopened) -> Result<()> {
        let full = self.ends[6];
        let log = self.stream(full);
        let pin = digest(&json!(["zyme.crash.log", 1, self.frames]))?;
        let h = &self.lineage;
        let anchor = &self.checkpoints[1];
        let target = &self.checkpoints[2];
        let head = encode(&data.image[..data.prefix]);
        let serial = encode(&data.image);
        let other = hash(&data.image);
        let candidates = json!([
            [anchor, true],
            [[other, full, target[2]], true],
            [[h, full, anchor[2]], true],
            [target, false]
        ]);
        push(
            jobs,
            "crash_checkpoint",
            json!([log, h, candidates]),
            anchor.clone(),
        );
        push(
            jobs,
            "crash_checkpoint",
            json!([self.stream(full - 1), h, [[target, true], [anchor, true]]]),
            anchor.clone(),
        );
        push(
            jobs,
            "crash_checkpoint",
            json!([log, h, [[target, true], [anchor, true]]]),
            target.clone(),
        );
        let mut repeat = self.frames[..2].to_vec();
        repeat.extend_from_slice(&self.frames);
        let end = full + self.ends[2];
        let overlap = json!([end, end, repeat]);
        push(
            jobs,
            "crash_suffix",
            json!([overlap, h, anchor]),
            json!([2]),
        );
        push(jobs, "crash_suffix", json!([log, h, target]), json!([]));
        let mut conflict = overlap.clone();
        conflict[2][2][3] = json!("ff".repeat(data.prefix));
        push(
            jobs,
            "crash_suffix",
            json!([conflict, h, anchor]),
            json!(["quarantine", self.ends[2], "conflict"]),
        );
        let mut cursor = Value::Null;
        let a = encode(&data.reads[0]);
        let b = encode(&data.reads[1]);
        for k in 1..=3 {
            let (count, staged) = if k == 3 { (2, 0) } else { (1, k) };
            let seal = digest(&json!(["zyme.crash.cursor", 1, pin, anchor, count, staged]))?;
            let view = if k == 3 {
                json!(["done", serial, null, seal])
            } else {
                json!(["more", head, [1, k, seal], seal])
            };
            push(
                jobs,
                "crash_rebuild",
                json!([log, h, anchor, cursor, 1]),
                view.clone(),
            );
            cursor = view[2].clone();
            let expected = if k == 3 {
                json!(["stable", serial])
            } else {
                json!(["hold", "incomplete"])
            };
            push(
                jobs,
                "crash_open",
                json!([log, h, anchor, view, serial, a, b]),
                expected,
            );
            if k != 3 {
                reject(
                    jobs,
                    "crash_rebuild",
                    json!([log, h, anchor, [1, k, other], 1]),
                );
            } else {
                for (idx, side) in [(4, "serial"), (5, "first"), (6, "second")] {
                    let mut args = json!([log, h, anchor, view, serial, a, b]);
                    args[idx] = json!(head);
                    push(jobs, "crash_open", args, json!(["quarantine", side]));
                }
            }
        }
        for at in 0..data.image.len() {
            let mut wrong = data.reads[1].clone();
            wrong[at] ^= 1;
            let id = 1 + self
                .offsets
                .iter()
                .take_while(|(_, end)| *end <= at)
                .count();
            push(
                jobs,
                "crash_diff",
                json!([serial, encode(wrong), self.offsets]),
                json!([[id, at, at + 1]]),
            );
        }
        push(
            jobs,
            "crash_diff",
            json!([serial, b, self.offsets]),
            json!([]),
        );
        Ok(())
    }
}

pub(super) fn append(jobs: &mut Vec<Value>, data: &Reopened) -> Result<usize> {
    let h = Boundaries::from(data)?;
    h.cuts(jobs, data);
    h.rebuild(jobs, data)?;
    Ok(h.ends[6] + 1)
}
