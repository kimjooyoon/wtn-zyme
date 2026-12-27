use super::*;
use crate::joined::bind;
use std::path::Path;

const WRITES: u64 = 1028;
const READS: usize = 4099;
const WIDTH: usize = 3;

struct Work {
    writes: Vec<u8>,
    queries: Vec<u8>,
    ack: Vec<u8>,
    reply: Vec<u8>,
    frame: Vec<u8>,
    packed: Vec<u8>,
    rev: String,
    seals: [String; 2],
}

impl Work {
    fn new(c: &mut Channel) -> Self {
        let events = workload(WRITES);
        let writes = text(&events);
        let series = c.call(&json!([64, 3, events]));
        assert_eq!(series[2][0], 3);
        let terms = [
            "balance a0\n",
            "balance a63 c0\n",
            "balance a65535 c65535\n",
        ];
        let queries = terms
            .into_iter()
            .cycle()
            .take(READS)
            .collect::<String>()
            .into_bytes();
        let reads = json!([2, READS, [[0], [63, 0], [65535, 65535]]]);
        let frame = serde_json::to_vec(&[&series[2], &reads]).unwrap();
        let rev = sha(&[]);
        let size = (frame.len() as u32).to_le_bytes();
        let full = [&size[..], &frame, &writes, &queries].concat();
        let seals = [78, 101].map(|mode| {
            let preview = c.call(&json!([64, mode + 1, rev, series[2], reads, ALL]));
            let plan = c.call(&json!([64, mode, rev, series[2], reads]));
            let seal = bind(mode, &rev, &full);
            assert_eq!(plan[1], json!([mode, 3, rev, seal]));
            assert_eq!(preview[1], plan[1]);
            assert_eq!(preview[2], plan[2]);
            assert_eq!(preview[4], 0);
            assert_eq!(plan[2][0], WRITES);
            assert_eq!(plan[2][2], READS);
            assert_eq!(plan[2][3], writes.len());
            assert_eq!(plan[2][4], writes.len() + queries.len());
            check_bytes(plan[3].as_str().unwrap().as_bytes(), &frame);
            seal
        });
        assert_ne!(seals[0], seals[1]);
        let stage = Stage::new();
        let root = stage.dir("oracle");
        let ack = add(&root, &writes);
        let reply = snapshot(&root, &queries);
        check_bytes(&history(&root), &writes);
        let mut packed = vec![98, 1];
        packed.extend(((READS - 1) as u16).to_le_bytes());
        packed.push((WIDTH - 1) as u8);
        for line in reply.split_inclusive(|b| *b == b'\n').take(WIDTH) {
            packed.extend(line);
        }
        Self {
            writes,
            queries,
            ack,
            reply,
            frame,
            packed,
            rev,
            seals,
        }
    }

    fn program(&self, root: &Path, arm: usize) -> Command {
        let mut cmd = local(root, "wtn-zyme-program");
        cmd.arg(["78", "101"][arm - 1])
            .arg(root)
            .arg(&self.rev)
            .arg(&self.seals[arm - 1])
            .args(ALL.map(|n| n.to_string()));
        cmd
    }

    fn sample(&self, arm: usize, rss: bool) -> Vec<u64> {
        let stage = Stage::new();
        let root = stage.dir("fresh");
        let costs = if arm == 0 {
            let (ack, a) = observe(&mut wtn(&root, "add"), &self.writes, rss);
            check_bytes(&self.ack, &ack);
            let (reply, b) = observe(&mut wtn(&root, "snapshot"), &self.queries, rss);
            check_bytes(&self.reply, &reply);
            vec![a, b]
        } else {
            let (stdout, a) = observe(&mut self.program(&root, arm), &self.frame, rss);
            let (ack, body) = stdout.split_at(self.ack.len());
            check_bytes(&self.ack, ack);
            if arm == 1 {
                check_bytes(&self.reply, body);
                vec![a]
            } else {
                check_bytes(&self.packed, body);
                let mut cmd = local(&root, "wtn-zyme-bridge");
                cmd.args(["99", "0"])
                    .arg(READS.to_string())
                    .arg(self.reply.len().to_string());
                let (reply, b) = observe(&mut cmd, body, rss);
                check_bytes(&self.reply, &reply);
                vec![a, b]
            }
        };
        check_bytes(&history(&root), &self.writes);
        costs
    }
}

pub(crate) fn collect(c: &mut Channel, samples: usize) -> Value {
    let t = Work::new(c);
    let witness = json!([
        [WRITES, READS, WIDTH],
        t.rev,
        t.seals,
        digest(&[&t.writes, &t.queries, &t.frame, &t.ack, &t.reply, &t.packed])
    ]);
    let mut rows = Vec::new();
    for i in 0..samples {
        let mut arms = [vec![[0; 2]; 2], vec![[0; 2]], vec![[0; 2]; 2]];
        for (metric, rss) in [false, true].into_iter().enumerate() {
            for k in 0..3 {
                let j = (i + k) % 3;
                let sample = t.sample(j, rss);
                assert_eq!(sample.len(), arms[j].len());
                for (pair, cost) in arms[j].iter_mut().zip(sample) {
                    pair[metric] = cost;
                }
            }
        }
        rows.push(json!([i, i % 3, arms]));
    }
    json!([witness, rows])
}
