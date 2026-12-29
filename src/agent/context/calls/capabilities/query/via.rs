use super::*;

const TOP: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Hit {
    indirect: bool,
    missing_key: u32,
    missing_seed: u32,
    id: Id,
    edge: Option<Arc>,
}

struct Terms<'a> {
    keys: [&'a str; 8],
    all: u8,
}

impl<'a> Terms<'a> {
    fn parse(query: &'a str) -> R<Self> {
        let mut result = Self {
            keys: [""; 8],
            all: 0,
        };
        let mut count = 0;
        for word in query.split([' ', '-', '_']).filter(|s| !s.is_empty()) {
            if !word.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err((27, 1));
            }
            if matches!(
                word,
                "a" | "the" | "for" | "and" | "to" | "of" | "how" | "do" | "i" | "can" | "with"
            ) || result.keys.contains(&word)
            {
                continue;
            }
            *result.keys.get_mut(count).ok_or((27, 1))? = word;
            result.all |= 1 << count;
            count += 1;
        }
        Ok(result)
    }

    fn mask(&self, text: &str) -> u8 {
        let mut matched = 0;
        for part in text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            if let Some(i) = self.keys[..self.all.count_ones() as usize]
                .iter()
                .position(|s| part.eq_ignore_ascii_case(s))
            {
                matched |= 1 << i;
                if matched == self.all {
                    break;
                }
            }
        }
        matched
    }

    fn best(&self, graph: &Graph, id: Id, node: &Node) -> Option<Hit> {
        if !node.kind.exported() && !matches!(node.kind, Contract | Metric) {
            return None;
        }
        let key = self.mask(node.key);
        let own = key | self.mask(node.tags);
        if own == 0 {
            return None;
        }
        let direct = Hit {
            missing_key: (self.all ^ key).count_ones(),
            indirect: false,
            missing_seed: 0,
            id,
            edge: None,
        };
        if own == self.all {
            return Some(direct);
        }
        if key == 0 {
            return None;
        }
        let missing = self.all ^ own;
        node.out
            .iter()
            .filter_map(|&(rel, other)| {
                if !matches!(
                    rel,
                    Uses | Offers
                        | MeasuredBy
                        | Input
                        | Output
                        | Requires
                        | ComparedAt
                        | ConsumedBy
                ) {
                    return None;
                }
                let n = &graph.nodes[&other];
                let peer = self.mask(n.key);
                if missing & !(peer | self.mask(n.tags)) != 0 {
                    return None;
                }
                Some(Hit {
                    missing_key: (self.all ^ (key | peer)).count_ones(),
                    indirect: true,
                    missing_seed: missing.count_ones(),
                    id,
                    edge: Some((rel, other)),
                })
            })
            .min()
    }
}

impl Graph {
    fn suggestion(&self, agent: Scope, id: Id, via: Option<Arc>) -> Value {
        let n = &self.nodes[&id];
        let evidence = via.map(|(rel, to)| json!([rel.key(), to, self.nodes[&to].key]));
        json!([id,n.key,n.state(agent),n.kind.key(),evidence,{"call":"find","args":[1,id],"take":2,"tokens":640}])
    }

    pub(super) fn via(&self, agent: Scope, query: &str) -> R<Vec<Value>> {
        if query.is_empty()
            || query.len() > 96
            || !query.is_ascii()
            || query.bytes().any(|b| b.is_ascii_control())
        {
            return Err((27, 1));
        }
        let mut buf = [0; 96];
        let s = &mut buf[..query.len()];
        s.copy_from_slice(query.as_bytes());
        s.make_ascii_lowercase();
        let term = std::str::from_utf8(s).map_err(|_| (27, 1))?.trim_ascii();
        if let Some(id) = self.exact_key(term) {
            return Ok(vec![self.suggestion(agent, id, None)]);
        }
        if term.contains('#') {
            return Ok(vec![]);
        }
        if let Some((key, purpose)) = market_lookup(term) {
            let id = self.id("source_graph")?;
            let n = &self.nodes[&id];
            return Ok(vec![
                json!([id,n.key,n.state(agent),n.kind.key(),["unverified",key,purpose],{"name":"zyme_graph","arguments":{"op":"lookup","key":key,"bytes":256}}]),
            ]);
        }
        let terms = Terms::parse(term)?;
        if terms.all == 0 {
            return Ok(vec![]);
        }
        let mut name = [0; 96];
        let normalized = &mut name[..term.len()];
        for (slot, c) in normalized.iter_mut().zip(term.bytes()) {
            *slot = if c == b' ' { b'_' } else { c };
        }
        let name = std::str::from_utf8(normalized).map_err(|_| (27, 1))?;
        if let Some(row) = crate::agent::context::tasks::review_name(name) {
            let id = self.id("tool_match")?;
            let n = &self.nodes[&id];
            return Ok(vec![
                json!([id,n.key,n.state(agent),n.kind.key(),["task",row[1]],{"call":"task","args":row[2]}]),
            ]);
        }
        let mut top = [None; TOP];
        for (&id, n) in &self.nodes {
            let Some(mut candidate) = terms.best(self, id, n) else {
                continue;
            };
            for slot in &mut top {
                match slot {
                    Some(old) if candidate < *old => std::mem::swap(old, &mut candidate),
                    None => {
                        *slot = Some(candidate);
                        break;
                    }
                    _ => {}
                }
            }
        }
        Ok(top
            .into_iter()
            .flatten()
            .map(|h| self.suggestion(agent, h.id, h.edge))
            .collect())
    }
}

fn market_lookup(term: &str) -> Option<(&'static str, &'static str)> {
    match term {
        "create wtn demand"
        | "create wtn need"
        | "wtn demand creation"
        | "wtn need creation"
        | "wtn improvement demand"
        | "preview wtn demand" => Some(("wtn#publish_many", "preview")),
        "find wtn demand" | "read wtn demand" | "wtn demand" => Some(("wtn#demand", "read")),
        "wtn feedback" | "wtn improvement report" => Some(("wtn#complain", "public_opt_in")),
        "wtn reward status" => Some(("wtn#reward_status", "author_read")),
        _ => None,
    }
}
