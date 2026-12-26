use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub ids: [u8; 5],
    pub test: u8,
    pub arg: u8,
}

impl Layout {
    pub fn words(&self) -> [[u8; 3]; 5] {
        let mut words = [[self.test, self.arg, self.arg]; 5];
        for (i, &id) in self.ids[1..].iter().enumerate() {
            words[usize::from(id)] = [10, i as u8, 0];
        }
        words
    }

    pub fn frame(&self, [mask, view]: Profile, variant: u8) -> Vec<u8> {
        let mut raw = vec![1, 4, mask, view, variant, 0, 5, 5, 0];
        for [op, x, y] in self.words() {
            raw.push(op);
            raw.extend(u64::from(x).to_le_bytes());
            raw.extend(u64::from(y).to_le_bytes());
        }
        for (i, &id) in self.ids.iter().enumerate() {
            raw.extend([if i == 0 { 9 } else { 0 }, id, 0]);
        }
        assert_eq!(raw.len(), 109);
        raw.extend(Sha256::digest(&raw));
        raw
    }

    pub fn load(&self, profile: Profile, variant: u8) -> Flow {
        let frame = self.frame(profile, variant);
        let (flow, actual) = Flow::load(&frame).unwrap();
        assert_eq!(actual, variant);
        assert_eq!(flow.image(actual).unwrap(), frame);
        flow
    }
}

pub fn enumerate(profile: Profile, tests: &[u8]) -> (Vec<Layout>, usize) {
    let mut valid = vec![];
    let mut rejected = 0;
    for &test in tests {
        for number in 0..3125 {
            let ids: [u8; 5] = std::array::from_fn(|i| (number / 5usize.pow(i as u32) % 5) as u8);
            if !(0..5).all(|i| ids.contains(&i)) {
                continue;
            }
            for arg in 0..5 {
                let layout = Layout { ids, test, arg };
                if arg < ids[0] {
                    valid.push(layout);
                } else {
                    assert_eq!(
                        Flow::load(&layout.frame(profile, 0)).err(),
                        Some((23, usize::from(ids[0])))
                    );
                    rejected += 1;
                }
            }
        }
    }
    (valid, rejected)
}

pub fn source(agent: &mut Agent, test: u8, slot: usize) -> (Plan, Vec<u8>, Value, Layout) {
    let job = json!([
        1,
        0,
        [],
        [
            [10, 0],
            [10, 1],
            [10, 2],
            [10, 3],
            [test, slot, slot],
            [54, 4],
            [48, 0],
            [48, 1],
            [48, 2],
            [48, 3]
        ]
    ]);
    let answer = agent.request(&json!([19, job])).unwrap();
    let src: Vec<u8> = from_value(answer[1].clone()).unwrap();
    assert_eq!(answer, json!([19, src, 4, [], 0, []]));
    let plan = compile(&src).unwrap();
    assert_eq!(
        agent.request(&json!([4, src])).unwrap(),
        json!([4, plan.graph()])
    );
    let artifact = plan.artifact();
    assert_eq!(
        agent.request(&json!([12, src])).unwrap(),
        json!([12, artifact])
    );
    let ids = std::array::from_fn(|i| from_value(artifact[3][i][1].clone()).unwrap());
    let arg = ids[slot + 1];
    let layout = Layout { ids, test, arg };
    assert!(arg < ids[0]);
    assert_eq!(artifact[2], json!(layout.words()));
    (plan, src, job, layout)
}

pub fn canonical(agent: &mut Agent, job: &Value, layout: Layout, profile: Profile) -> Flow {
    let [mask, view] = profile;
    let spec = json!([1, 4, [], mask, view, job]);
    let flow = Flow::from_slice(&serde_json::to_vec(&spec).unwrap()).unwrap();
    let canonical = Flow::compile(&spec).unwrap();
    let image = layout.frame(profile, 0);
    let bound = agent.request(&json!([39, spec])).unwrap();
    let reply = agent.request(&json!([50, spec, 0])).unwrap();
    assert_eq!(reply, json!([50, bound[1], 0, image]));
    assert_eq!(
        bound[3][2],
        agent.request(&json!([4, bound[2][6][3]])).unwrap()[1]
    );
    assert_eq!(flow.image(0).unwrap(), image);
    assert_eq!(canonical.image(0).unwrap(), image);
    flow
}
