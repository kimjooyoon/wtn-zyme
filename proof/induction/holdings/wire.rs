use super::*;
use std::fmt::Write;

include!("../matched/host.rs");

impl Host {
    fn pages(&self, log: &[Event], query: &str) -> Vec<u8> {
        self.disk(log);
        let result = response(self.execute(None, query));
        self.disk(log);
        result
    }
}

fn canonical(actor: u16, reading: &Reading) -> Value {
    let (free, earned, more, items) = reading;
    let who = format!("a{actor}");
    let mut held = vec![];
    for &(id, x, y) in items {
        let reward = match (x, y) {
            (0, n) => json!(n),
            (n, 0) => json!({"free":n,"earned":null}),
            _ => json!({"free":x,"earned":y}),
        };
        held.push(json!({"amount":null,"bond":null,"by":"","claim":format!("c{id}"),"due_on_day":null,"payer":who,"phase":"offered","reward":reward,"stake":null}));
    }
    if let Some(id) = more {
        held.push(json!({"more":format!("balance {who} c{id}")}));
    }
    json!({"who":who,"has":free+earned,"can_withdraw":(*free !=0).then_some(*earned),"today":0,"held":held})
}

pub fn compare(agent: &mut Agent, log: &[Event], denied: &[Event], walks: &[Walk]) -> usize {
    let spec: Value = serde_json::from_str(include_str!("../matched/scope.json")).unwrap();
    let access: Access = from_value(spec["access"].clone()).unwrap();
    let hosts = [Host::new(70), Host::new(72)];
    assert_eq!(write(&hosts, &[], &[], access, log), None);
    let ids = walks.iter().map(|w| w.actor).collect::<Vec<_>>();
    let view = observe(&hosts, log, &ids, agent);
    for (w, field) in walks.iter().zip(view.fields) {
        let (free, earned, ..) = w.pages[0].1;
        assert_eq!(field, (free + earned, (free != 0).then_some(earned)));
    }
    let mut query = String::new();
    let mut expected = vec![];
    for walk in walks {
        for (from, row) in &walk.pages {
            match from {
                Some(id) => writeln!(query, "balance a{} c{id}", walk.actor),
                None => writeln!(query, "balance a{}", walk.actor),
            }
            .unwrap();
            serde_json::to_writer(&mut expected, &canonical(walk.actor, row)).unwrap();
            expected.push(b'\n');
        }
    }
    let check = || {
        for h in &hosts {
            let reply = h.pages(log, &query);
            assert_eq!(reply.len(), expected.len());
            for (n, (actual, want)) in reply
                .split(|x| *x == b'\n')
                .zip(expected.split(|x| *x == b'\n'))
                .enumerate()
            {
                assert_eq!(actual, want, "{n}");
            }
            assert!(reply == expected);
        }
    };
    check();
    assert_eq!(write(&hosts, log, log, access, denied), Some((7, 1)));
    check();
    expected.len()
}
